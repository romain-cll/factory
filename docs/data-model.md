# Factory data model

Beta data model, built block by block with Romain. Postgres, `tenant_id` on every row, RLS as a safety net, archiving instead of deletion.

Legend: **validated** · *in discussion* · after beta

Vocabulary, to keep discussions unambiguous: a **thread** is a flat timeline of messages inside a channel; a **session** is one agent's working context in that thread, and it is what the provider reads; an **execution** is one wake-up of a session, and it has no row of its own.

## Progress

1. **Foundation**: accounts, workspaces, categories and channels done
2. **Agents, workflows, steps** done
3. **Triggers and sessions** done (the `runs` table became `agent_sessions` on December 14th, migration `1012`; the transcript, the tool registry and the desktop session panel ship with it)
4. **Messaging (channels, threads, mentions), published state, memory** done
5. **Cascading settings, circuit breakers, approvals** done
6. **Providers, models, secrets** done
7. **Global log** done
8. **Global review** done

## December 7th redesign · categories, channels, agents

Discord-style model, validated by Romain. This redesign replaces everything about groups in the blocks below.

- validated **No more `groups` table.** A category is a channel with `kind = category` (like Discord); channels point to it via `parent_id`. A category groups channels (e.g. "Marketing", one channel per platform) and carries default values. It is no longer a security boundary.
- validated Database integrity: `parent_id` only points to a `category` (composite foreign key on `(tenant_id, parent_id, 'category')`); a category has no parent (CHECK); it never has messages. Later, other kinds are added by widening the CHECK on `kind` (e.g. `voice`).
- validated **Agents are created at workspace level**, outside categories, like a bot. Each has a direct conversation with you. You add it to the channels you want, including across several categories. End of "one agent = one group".
- validated **Access goes through the channel** (`channel_members`). A public channel inherits its category's members plus its own; a private channel (`is_private`) accepts only its listed members. An agent reads only the channels it is a member of, its direct conversations, and its memory. December 27th: the same predicate governs the mention wake — an agent is woken only in a channel it is an effective member of (see block 4).
- validated **Removed**: `group_id` everywhere, group-based RLS, `visibility`, `group_access_grants`, `permissions.accepted_senders` and the "strict rules between groups". Content tables carry `channel_id` when they have one (`messages`, `mentions`, `agent_sessions`, `memories`, `events`).
- validated **Action security lives in the tools.** An agent can only do what its tools allow; calling another agent is a tool, and that is where controls will be added (e.g. a "sensitive" flag on a channel, after beta). We keep quarantine, the guardian, provenance and invisible secrets. DB safety net: the Postgres role of agents has no right to write to `settings` or `secrets`.
- accepted risk An agent that is a member of both a private and a public channel can pass info from one to the other (like Slack, Discord, OpenBot). If that becomes a problem: "sensitive" flag later.

## December 14th redesign · thread cockpit, agent sessions, tools

Validated by Romain on December 14th. Replaces the old idea that a thread itself is the provider conversation, and the old approval-as-a-message.

- validated **A thread is a cockpit, never a provider conversation.** Humans and agents publish in the same flat timeline (`messages`), and that timeline is sent to no model. What goes to the provider is the agent's session.
- validated **One session per agent per thread** (partial `UNIQUE (tenant_id, thread_root_id, agent_id)` while active and while the thread is not null): the schema makes a second one impossible. A session outlives its executions — every wake-up in that thread appends to the same one, so the agent keeps its reasoning, its tool results and its questions.
- validated **Sub-sessions go one level deep**: a session may carry a `parent_session_id`, a sub-session may not. Enforced where a session is created, plus a test — a CHECK cannot see a grandparent. Deeper work means a new session in the thread, not a deeper tree.
- validated **`agent_sessions.channel_id` is kept even though the thread already carries it**: RLS filters a row without a join, and the per-channel listing is the hot query. A composite foreign key on `(tenant_id, channel_id, thread_root_id)` makes the duplication impossible to drift.
- validated **The session transcript is the provider conversation**, one append-only `jsonb` document (`agent_sessions.transcript`) in a provider-neutral shape, projected per provider at call time. Entries are frozen once written: never updated, never reordered. The same transcript at every turn is what keeps the provider's prefix cache valid.
- validated **The thread feeds the session; the session only writes the thread to answer.** A message that mentions the agent appends to its session; if an execution is in flight it is queued and delivered after the current tool result, so piloting never interrupts a tool call half applied. Only the final answer of an execution is published back in the thread. December 17th: that answer is written by the `publish` tool, never automatically, and an execution publishes **one** message.
- validated **An agent reads the thread through a tool** (`read_thread()`, capped in characters), never as implicit context: a thread is long, multiuser and noisy, and the session decides what it needs.
- validated Dec 17th **A person is named by her mention, never by her name or her email, in anything a provider reads.** `read_thread` and the destination line of the system prompt write `<@uuid>` - the exact format the composer writes, so the model can answer by mentioning her - and `agent <name>` for an agent. No account name, no email leaves the workspace: the prompt goes to the provider. `accounts.name` is a display name, initialized to the username at signup (it used to be a copy of the email).
- validated **The user can open and pilot a session** from the thread, like a Claude Code session: read its tool calls and its reasoning, write into it to correct or add information.
- validated **Tool calls, results and reasoning live in the session, not in `messages`.** A tool result is a provider input, not a conversation contribution, and it is not displayed to the channel by default. We store it whole and send it whole: capping belongs to the tool, never to the projection. One global setting caps every tool (`limits.tool_output_chars`), per-tool overrides later; a tool that must return more pages it. Claude Code truncates its Bash output at 30k characters, middle-truncated (head and tail kept) and raiseable to 150k.
- validated **Statuses are the ones a human acts on**, not the machine ones: `running` (working, a tool included), `waiting_user` (it needs an answer), `failed`, `done`. Without a read state there is nothing else to show. A session waiting on a tool stays `running`; a client tool nobody answers times out into `failed`.
- validated **An approval is a pending tool call**, not a message: `messages.kind` loses `approval_request` and `approval_response`. Answering resolves the call, exactly like a question or a command result.
- validated **Tools are declared in code, and the list is not frozen by the backend**: a registry (location `server` or `client`, JSON schema, risk flags) that also takes at runtime the tools an MCP server exposes, flattened as `mcp__<server>__<tool>` like Claude Code.
- validated **The guardian judges the call, not the tool**: `ls` and `rm -rf` are the same tool, so the decision reads the arguments; the static flags (irreversible, paid, outbound, speaks in your name) are a first filter, not the decision.
- validated **A tool error is a result**, handed back to the model so it can adapt; only an infrastructure failure kills the execution.
- validated **Nothing is dropped on the way to the provider.** A session lives as long as its thread, so it can outgrow a context window; the answer is a tool that returns less, then an automatic compaction of the session (like the auto-compact of the coding agents), not a silent truncation of what the model gets. When we cannot fit, the provider errors and we surface `context_exceeded`.
- validated **No read state on sessions.** An agent always publishes the conclusion of its session in the thread, so the session itself is never something you have to read: the thread is where you see that there is something new, and the session is opened on demand for the detail. "Unread" belongs where it is read, at the channel and thread level, and comes later.
- validated **One door in, one door out.** Everything a session receives — a mention in the thread, a note written in the session — is appended to `agent_sessions.pending_inputs`, and nothing else ever writes `transcript`: the drain is its only writer. At the drain the session appends the tool results, moves the whole queue into the transcript in one transaction, and sends a single provider request. Three queued inputs cost one turn, not three.
- validated **The drain happens at the tool-call boundary**, which is the only legal place for a user entry in a provider transcript (it refuses a message between a call and its result). That is why the message is a *steer*: the model sees it before its next decision. Claude Code and Cursor drain at the same point; Codex calls it steer (Enter) as opposed to queue (Tab, next turn). We take steer as the default and a per-message queue later.
- validated **The queue is visible and editable**, per the three tools we compared: whoever reads the thread sees what is waiting, and an author can withdraw or edit an input before the drain. A note in the queue must be visible to the thread's other members, not only to its author.
- validated **Two writes, one transaction**: appending a mention to `pending_inputs` happens in the same transaction as its `messages` insert, so a message can never exist in the thread without the session knowing, and never the reverse. The wake is idempotent (`UPDATE … WHERE status = 'done' RETURNING`): three mentions on an idle session fill the queue once and start one execution. modified 2026-12-30 With the durable queue (see [architecture-execution.md](./architecture-execution.md)) the same transaction also **enqueues the wake job** (pgmq) — the enqueue is the third write of the same transaction, so a committed message always has a durable wake behind it.
- validated **The session row lock is never held across a provider call** — only for the drain — so a mention arriving while the agent streams never blocks the composer.
- validated Dec 14th **Stopping is immediate, and `cancelled` is the only state it needs.** No column and no cancellation table: the endpoint writes `status = 'cancelled'` and emits a Postgres `NOTIFY` in the same transaction, and the worker holding the lease LISTENs and aborts the open provider stream (amended 2026-12-31, roadmap step 5, PR #60 — previously an in-process signal). That is how a provider learns that generation stops, since there is no stop message in the protocol: closing the stream is the stop. A turn that had produced text appends it as an `assistant` entry, which is valid on its own, so the work up to that point is kept; pending calls are closed with an `is_error` result marked `cancelled`, which keeps the transcript valid. Every status write is guarded by `WHERE status = 'running'`, so a late `done` cannot overwrite a `cancelled`, and a task that missed the signal stops at its next boundary. Claude Code behaves the same way: Escape stops the running tool immediately and the interrupted action is not completed. A client tool kills its own process: the stop button lives in the same app that spawned it, so the desktop stops it locally and reports an `is_error` result marked `cancelled`. A stop issued from any device or process reaches the holding worker through NOTIFY, and a worker that misses the notification still stops at its next boundary, since the guarded `cancelled` write is authoritative (amended 2026-12-31, PR #60).
- validated **The composer is never disabled** while an agent works: sending writes to the queue, not to the model.
- validated **A turn with N tool calls is still one exchange.** The assistant answers once with N calls, we wait for all of them, then send one request carrying all N results (Anthropic: N `tool_use` blocks, answered by N `tool_result` blocks in the next user turn; OpenAI and Mistral: N `tool_calls`, then N `tool` messages, all in the same request). Running them one at a time in beta costs latency, never a format change.

## Diagram

```mermaid
erDiagram
  ACCOUNTS ||--o{ WORKSPACE_MEMBERS : "belongs via"
  WORKSPACES ||--o{ WORKSPACE_MEMBERS : "gathers"
  WORKSPACES ||--o{ SETTINGS : "settings"
  CHANNELS |o--o{ SETTINGS : "category or channel level"
  WORKSPACES ||--o{ SECRETS : "secrets"
  CHANNELS |o--o{ SECRETS : "category or channel level"
  WORKSPACES ||--o{ CONFIGS : "configs"
  CONFIGS ||--o{ CONFIG_SNAPSHOTS : "versions"
  CONFIGS ||--o{ AGENTS : "model of"
  CONFIGS ||--o{ WORKFLOWS : "model of"
  CONFIG_SNAPSHOTS ||--o{ AGENTS : "applied version"
  WORKSPACES ||--o{ AGENTS : "contains"
  CONFIG_SNAPSHOTS ||--o{ WORKFLOWS : "applied version"
  AGENTS ||--o{ WORKFLOWS : "runs"
  AGENTS ||--o{ TRIGGERS : "woken by"
  WORKSPACES ||--o{ CONNECTIONS : "connected accounts"
  AGENTS |o--o{ CONNECTIONS : "own account"
  CONNECTIONS |o--o{ TRIGGERS : "listens to"
  CONNECTIONS ||--o{ EXTERNAL_ITEMS : "receives"
  AGENT_SESSIONS |o--o{ EXTERNAL_ITEMS : "quarantine"
  TRIGGERS |o--o{ AGENT_SESSIONS : "awakened"
  AGENTS ||--o{ AGENT_SESSIONS : "works in"
  CHANNELS ||--o{ AGENT_SESSIONS : "lives in"
  AGENT_SESSIONS |o--o{ AGENT_SESSIONS : "parent session (sub-agent)"
  AGENT_SESSIONS ||--o{ BUDGET_RESERVATIONS : "reserves"
  WORKSPACES ||--o{ CHANNELS : "contains"
  CHANNELS |o--o{ CHANNELS : "parent category"
  CHANNELS ||--o{ CHANNEL_MEMBERS : "members"
  CHANNELS ||--o{ MESSAGES : "contains"
  MESSAGES |o--o{ MESSAGES : "flat thread (thread_root_id)"
  MESSAGES |o--o{ AGENT_SESSIONS : "its thread (thread_root_id)"
  AGENT_SESSIONS ||--o{ MESSAGES : "answer published by"
  ACCOUNTS |o--o{ MESSAGES : "writes"
  AGENTS |o--o{ MESSAGES : "writes"
  ACCOUNTS |o--o{ CHANNEL_MEMBERS : "member"
  AGENTS |o--o{ CHANNEL_MEMBERS : "member"
  CHANNELS |o--o{ MEMORIES : "channel memory"
  AGENTS |o--o{ MEMORIES : "agent memory"
  AGENT_SESSIONS ||--o{ EVENTS : "log"
  WORKSPACES ||--o{ EVENTS : "log"
  ACCOUNTS |o--o{ MEMORIES : "personal memory"

  ACCOUNTS {
    uuid id PK
    text email UK
    text unique_username UK "unique handle, required at signup"
    text name "display name, the username at signup; never sent to a provider"
    timestamptz archived_at
  }
  WORKSPACES {
    uuid id PK "= tenant_id"
    text name
    timestamptz archived_at
  }
  WORKSPACE_MEMBERS {
    uuid tenant_id PK,FK
    uuid account_id PK,FK
    text role "owner only in beta"
    timestamptz archived_at
  }
  CONFIGS {
    uuid tenant_id FK
    uuid id PK
    text kind "agent, workflow"
    text name
    text status "draft, active"
    text content "md or JSON, working version"
    text content_hash
    timestamptz archived_at
  }
  CONFIG_SNAPSHOTS {
    uuid tenant_id FK
    uuid id PK
    uuid config_id FK
    text content_hash
    text content "exact copy, frozen"
  }
  AGENTS {
    uuid tenant_id FK
    uuid id PK
    uuid config_id FK
    uuid config_snapshot_id FK
    text name
    text status
    timestamptz archived_at
  }
  WORKFLOWS {
    uuid tenant_id FK
    uuid id PK
    uuid agent_id FK
    uuid config_id FK
    uuid config_snapshot_id FK
    text status
    timestamptz archived_at
  }
  TRIGGERS {
    uuid tenant_id FK
    uuid id PK
    uuid agent_id FK
    uuid workflow_id FK "empty = free agent"
    text kind "schedule, webhook, connector_event"
    uuid connection_id FK "if connector_event"
    text event_key "e.g. event_created"
    jsonb config "cron, filter..."
    bool enabled
    timestamptz archived_at
  }
  CONNECTIONS {
    uuid tenant_id FK
    uuid agent_id FK "empty = workspace"
    uuid id PK
    text kind "model_provider, app"
    text connector_key "e.g. google_calendar"
    text name "e.g. Personal agenda"
    text secret_name "token in secrets"
    numeric monthly_budget_cap "empty = no cap"
    text status
    timestamptz archived_at
  }
  EXTERNAL_ITEMS {
    uuid tenant_id FK
    uuid id PK
    uuid connection_id FK
    text external_ref "id at the source"
    text raw "raw content, quarantine only"
    jsonb extracted "typed extract, validated"
    uuid session_id FK "quarantine session"
  }
  AGENT_SESSIONS {
    uuid tenant_id FK
    uuid id PK
    uuid channel_id FK
    uuid thread_root_id FK "empty only for an automatic wake, before it picks one"
    uuid agent_id FK "one session per agent per thread"
    uuid parent_session_id FK "sub-agent session, empty otherwise"
    uuid trace_id
    text kind "agent, quarantine"
    text status "running, waiting_user, done, failed, cancelled"
    text error_code "last failure, the attempts are in events"
    text error_message
    jsonb pending_inputs "document: the queue, mentions and session notes, FIFO"
    jsonb transcript "document: append-only, frozen, provider-neutral, drain only"
    text system_prompt "instructions frozen at birth, never rewritten (Dec 17th)"
    uuid execution_id "current execution, set at claim, checked at finish (2026-12-30)"
    uuid lease_owner "worker instance holding the lease (2026-12-30)"
    timestamptz lease_expires_at "lease deadline, heartbeated during execution (2026-12-30)"
    int replay_attempts "poison pill: max 3 replays per execution, checked at claim (2026-12-30, enforced PR #61)"
    timestamptz last_activity_at "so listing sessions never parses the transcript"
    timestamptz created_at
    timestamptz archived_at
  }
  BUDGET_RESERVATIONS {
    uuid tenant_id FK
    uuid session_id FK
    numeric max_cost "estimate before the call"
    timestamptz created_at
  }
  CHANNELS {
    uuid tenant_id FK
    uuid parent_id FK "its category, empty otherwise"
    uuid id PK
    text kind "category, channel, direct"
    text name
    bool is_private "listed members only"
    timestamptz archived_at
  }
  CHANNEL_MEMBERS {
    uuid tenant_id FK
    uuid channel_id FK
    uuid account_id FK "one of the two"
    uuid agent_id FK "one of the two"
  }
  MESSAGES {
    uuid tenant_id FK
    uuid id PK
    uuid channel_id FK
    uuid thread_root_id FK "empty = root message (starts a thread)"
    uuid session_id FK "producing session, empty = human"
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text kind "text, question; a new kind widens the CHECK"
    text body
    jsonb payload "kind-specific; a question carries its answer {text, by, at}"
    bool external_origin
    timestamptz created_at
  }
  MEMORIES {
    uuid tenant_id FK
    uuid channel_id FK "empty = workspace, agent or personal"
    uuid agent_id FK
    uuid account_id FK "personal memory"
    uuid id PK
    text name
    text description "one line"
    text body "short markdown"
    text category
    text origin "stated, inferred, external"
    uuid[] source_message_ids
    text quote
    date expires_at
    timestamptz edited_by_human_at
    timestamptz archived_at
    text archive_reason
  }
  EVENTS {
    uuid tenant_id FK
    uuid channel_id FK "empty = outside a channel"
    uuid id PK
    timestamptz created_at "partitioned by month"
    uuid trace_id
    uuid session_id FK
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text category "model, tool, guard, message, session..."
    text type "call, decision, changed..."
    jsonb data "detail, never a secret"
  }
  SETTINGS {
    uuid tenant_id FK
    uuid channel_id FK "category or channel"
    uuid agent_id FK "empty = above"
    uuid workflow_id FK
    text step_key
    text key
    jsonb value
    timestamptz updated_at
  }
  SECRETS {
    uuid tenant_id FK
    uuid channel_id FK
    uuid agent_id FK
    uuid workflow_id FK
    text step_key
    text name
    bytea ciphertext
    int key_version
    timestamptz updated_at
  }
```

## Common conventions

- validated Every row carries `tenant_id` (the workspace), and `channel_id` when it belongs to a channel. RLS filters on the workspace and on channel membership.
- validated When an action is taken, the row always records both the workspace **and** the author, without going through a join. The rest (agent name, mission, etc.) is found via the link.
- validated The author is written with two columns, `actor_account_id` and `actor_agent_id`, exactly one of which is filled (CHECK constraint).
- validated Composite foreign keys `(tenant_id, id)`: the database refuses a row of one workspace pointing to an agent or a channel of another workspace.
- validated No deletion: an `archived_at` column (empty while the object is active), to preserve links.
- validated All technical naming (tables, columns, values) is in English, snake_case, tables plural. Displayed texts remain in French.
- validated Archiving exceptions, deleted for real: `settings` and `secrets` are removed (the log keeps the trace), `budget_reservations` (living table). Everything else is archived.
- validated Rows without a channel: the UI sees everything; an agent reads the workspace settings and memory, yours and its own, never the workspace events.
- validated Starter indexes, to adjust with usage: `(tenant_id, channel_id)` on content tables, `channel_members (agent_id)`, `messages (channel_id, thread_root_id, created_at)`, active `agent_sessions` (partial index on status), full text (GIN) on `memories` and `messages`.
- validated We keep the name `tenant_id` (usual RLS vocabulary); it points to `workspaces.id`. We repeat it on every row because RLS filters row by row without a join. For the rest, we only duplicate when useful.
- validated Identifiers are `uuid` v7 (sortable by date), and `created_at` on every table, omitted from the diagram.

## Session transcript · document format

validated December 14th. Two columns of `agent_sessions` hold it: `transcript` (what the provider read) and `pending_inputs` (what the session was told but has not integrated yet). Both use the same envelope, so one function appends to both.

```text
Document = { version: 1, entries: Entry[] }

Entry =
  { id, at, role: "user",      text }
  { id, at, role: "assistant", text?, calls?: ToolCall[] }
  { id, at, role: "tool",      call_id, name, content, is_error }
  { id, at, role: "marker",    execution_id, kind: "published" }   (2026-12-30, internal only)

ToolCall = { id, name, args }
```

- validated 2026-12-30 **`marker` entries are internal only, never projected to providers.** The `publish` tool writes `{ role: "marker", execution_id, kind: "published" }` in the same transaction as the message insert, under `FOR UPDATE` on the session row: the one-message-per-execution guard becomes a transcript fact keyed by `execution_id`, so it survives a replay handover (the in-memory flag it replaces would reset). Skipped in the provider projection (`message_of` becomes a filter_map), accepted in `validate()`, filtered in desktop rendering — the exhaustive matches force explicit handling at every consumption point. See [architecture-execution.md](./architecture-execution.md). **Implemented in PR #58** (2026-12-31, pulled forward from roadmap step 6, owner-approved).

- validated **`id` is the message id** for an entry that came from the thread: provenance and deduplication in one field, no `source` column. A session note gets a fresh uuid, so nothing collides, and "already integrated?" is an id comparison.
- validated **`args` is structured, not a JSON string.** Providers want a string and we serialize at projection time; storing the string would mean parsing it again to render a question form.
- validated **`content` is the string the model reads.** No display field and no structured field: the UI formats and truncates generically, and a tool that deserves better formatting fixes its own output.
- validated **No `system` entry.** The system prompt is assembled at every turn from the agent's mission, which `configs` and `config_snapshots` already version, so editing a mission applies to an existing session instead of freezing inside its transcript.

Invariants, all testable:

1. An `assistant` entry with calls is immediately followed by the results of those calls, in the same order. One exception, and only one: a session waiting for a person stops on open calls, and they are then the very last thing in the document - an open call followed by anything else is invalid.
2. No entry is ever edited or removed. The assistant enters only once its turn is complete: the text being written stays ephemeral, in the WebSocket frames.
3. `pending_inputs` never goes to the provider. At the drain: the `tool` entries first, then the queued ones, in one transaction.
4. A session that restarts with unanswered calls closes them with error results, which restores invariant 1.
5. `pending_inputs` only holds `user` entries in practice, but shares the same type: one drain path.
6. (2026-12-30) `marker` entries are exempt from the ordering invariants: they are internal bookkeeping, appended in the publish transaction, skipped by the projection and by rendering. `validate()` accepts them anywhere and the projection never sees them.

Projection, where the neutrality is paid for:

| | Mistral and OpenAI | Anthropic |
| --- | --- | --- |
| an `assistant` entry with two calls | `{role: "assistant", content: null, tool_calls: [...]}` | `{role: "assistant", content: [{type: "tool_use", ...}]}` |
| two `tool` entries | two messages `{role: "tool", tool_call_id, content}` | one user message with two `tool_result` blocks |
| system prompt | first message, `{role: "system"}` | the `system` parameter, outside the messages |

Anthropic groups the results into a single message and takes the system prompt out of the array: storing one provider's format would turn each of those into a migration. Because it is neutral, a session can also change provider between turns, which makes the agent's `fallback_model` real, since call ids are only opaque strings paired inside the transcript.

Deliberately absent: usage, cost and model (they live in `events`, `category = model`), the tool catalogue (the registry provides it per request), and the text of a turn in progress.

Later, and where each one lands: images as a `user` entry with ordered parts; reasoning as a `reasoning` field of the `assistant` entry, not a new role, because Anthropic treats it as a block of the same message; compaction as the only operation allowed to break immutability, inserting a summary at the head and archiving the prefix. `version` exists for that, and for re-projecting old documents after a format change.

## Block 1 · Foundation

### accounts

validated

A person. The only table without `tenant_id`, since an account can belong to several workspaces. RLS: you see your own account and those of the members of your workspaces.

| Field | Type | Role |
| --- | --- | --- |
| id | uuid | Primary key |
| email | text | Unique, used to log in |
| unique_username | text | Unique handle (UC), required at signup, 3-30 chars lowercase/digits/_/-. Mentions use the stable `id` (`<@uuid>`), not this handle |
| name | text | Display name |
| archived_at | timestamptz | Account closed, its traces remain |

### workspaces

validated

The workspace, i.e. the tenant. Its `id` is the `tenant_id` carried by all other rows.

| Field | Type | Role |
| --- | --- | --- |
| id | uuid | Primary key, = tenant_id |
| name | text | Display name |
| archived_at | timestamptz | Workspace closed |

### workspace_members

validated

Account ↔ workspace link table, created from the beta to avoid a migration (many-to-many later). The beta remains a single-user tool: a single `owner` row per workspace, no permission management between users.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Primary key with account_id, to workspaces |
| account_id | uuid | To accounts |
| role | text | `owner` only in beta |
| archived_at | timestamptz | Member removed, its actions remain attributed |

### channels

validated Dec 7th

Categories, channels and direct conversations in a single table, like Discord. A category groups channels and gives its members and default settings to its public channels.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | To workspaces |
| id | uuid | Primary key |
| kind | text | `category`, `channel` or `direct` (later `voice`…) |
| parent_id | uuid | The category of a `channel`; empty for a category or a direct |
| name | text | E.g. Marketing, #linkedin |
| is_private | bool | True = only the channel's listed members, not the category's |
| archived_at | timestamptz | Archived |

## Settings and secrets · the cascade

One row = one value set at one level. The more level columns a row fills, the more specific it is. For a step, the engine reads its whole chain (step → workflow → executing agent → channel → category → workspace) in one query and keeps, for each key, the most specific value.

| Level | Columns filled | `limits.tool_output_chars` |
| --- | --- | --- |
| workspace | tenant_id | 20000 |
| Dev category | + channel_id (the category) | 50000 |
| "summarize" step | + agent_id, workflow_id, step_key | 8000 |

Result: the "summarize" step caps tool output at 8000 chars, the rest of the Dev category at 50000, everything else at 20000.

modified 2026-12-27 The model family is catalogued as per-level keys (`agent.model`/`agent.key`, `workflow.model`/`workflow.key`, `step.model`/`step.key`, plus a `.fallback` each), settable only at agent, workflow and step levels — never at workspace, category or channel. Inheritance is **dynamic**: the workflow and step levels inherit from the **executing agent** at runtime, not from a static parent, and the model and its key reference are taken from the same rank (a coherent pair). Example: agent Fred (model C on key A) runs a workflow whose "recherche" step overrides model B on key B; the workflow and its other steps inherit C/A from Fred, and agent Bob (model A on key A) running the same workflow gets A/A everywhere except the "recherche" step, which keeps B/B. The `*.key` value is the UUID of a `secrets` row (which carries the provider), never the secret itself.

- validated Settings and secrets in two separate tables, built on the same principle, treated the same at all levels.
- validated An agent never modifies a setting or a secret. The agents' connection has no right to write to these tables. Only the UI, used by a person, writes. The builder can only propose.
- validated Explicit level columns (not a generic `target_type` + `target_id`), so the database checks that the target exists and belongs to the same workspace.
- validated The workspace level = a row without `channel_id` nor `agent_id`. modified Dec 7th A row targets either a category or a channel (`channel_id`), or an agent and below (`agent_id`, `workflow_id`, `step_key`), never both (CHECK). For a session, the origin channel counts before the category, and the agent before the channel.
- validated The list of possible keys and their format are defined in code, not in the database. modified 2026-12-27 The registry lives in `crates/shared` (the `CATALOG` of `SettingSpec`: key, value schema, allowed levels, default, references). The catalogue is the **write-time** reference only — a key exists, its value shape is valid, its level is allowed; resolution reads the rows only. Defaults are **seeded**: at workspace creation the API inserts one workspace-level row per key that has a default (e.g. `limits.tool_output_chars` = 20000), migration `1018` backfills existing workspaces, and any future defaulted key ships its own additive backfill (migration `1019` backfills `limits.max_agent_mentions` = 3). A key without a default (e.g. `agent.model`) gets no row and resolves to `unset` until set, the consumer then applying its own fallback (e.g. the provider default at call time). Deleting a seeded workspace-level row resets it to the catalogue default in the same transaction, so every workspace keeps a row for every defaulted key; deleting any other row deletes it (404 when absent). modified 2026-12-28 The first consumers are **plugged**: the engine resolves `limits.tool_output_chars` once per execution into `ToolContext.tool_output_chars` (every tool truncates with it, the `OUTPUT_CHARS` constant is gone), and the shared posting path resolves `limits.max_agent_mentions` at mention-parse time (the `MAX_AGENT_MENTIONS` constant is gone). The model keys stay cataloged but unplugged — the engine keeps reading the `agents.model` columns. modified 2026-12-31 The model family is **plugged** (docs/design-model-plugging.md): the engine resolves `agent.model` + `agent.key` (+ optional `agent.model.fallback`) once per execution over the session's chain via `shared::cascade::resolve_model`; an unset pair fails the execution with `model.unset` (an explicit error, revising the provider-default fallback mentioned above for this key); a `provider.call_failed` before any token retries once with the fallback model; migration `1021` backfilled the `agents.model` / `agents.fallback_model` columns into agent-level rows and dropped them.
- validated No history table: the row is modified in place, and the global log records who changed what, the old and the new value. For a secret, the log notes only that it changed, never its value. A removed setting is deleted (nothing points to it), the log keeps the trace.
- after beta Discord-style roles for permissions (what one is allowed to do), for agents then humans: `roles`, `role_permissions`, `role_assignments`.

### settings

validated

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Always filled |
| channel_id | uuid | Category or channel; empty = workspace or agent |
| agent_id | uuid | Empty = channel level or above |
| workflow_id | uuid | Empty = agent level or above |
| step_key | text | Filled = step level |
| key | text | E.g. `agent.model`, `agent.key`, `limits.tool_output_chars`, `limits.max_agent_mentions` |
| value | jsonb | Validated by the key's schema in the registry |
| updated_at | timestamptz | Last modification (history is in the log) |

Uniqueness: a single row per level and per key, with `UNIQUE NULLS NOT DISTINCT` (two empty level columns count as equal). Who set it: in the log, not in a column (a single person in beta).

### secrets

validated

Same level columns. The value is encrypted with the master key, stored outside the database. The engine decrypts and injects the secret at call time. The agent never sees it.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id … step_key | uuid | Like `settings` |
| name | text | E.g. `anthropic_api_key` |
| ciphertext | bytea | Encrypted value (with its nonce) |
| key_version | int | Which master key encrypted it, to be able to rotate |
| updated_at | timestamptz | Last modification |

## Block 2 · Agents, workflows, steps

- validated modified Dec 7th An agent is unique in the workspace and can be a member of several channels, in several categories (see the redesign).
- validated We distinguish the **config** (the reusable model, in the format of a Claude agent .md, stored in the database) and the **instance** (the real agent, in the workspace). An agent config "Dev" can give 15 agents: 15 separate entities, same starting config. Same principle for workflows.
- validated A workflow (instance) belongs to a single agent; we duplicate it if needed.
- validated **Changed on December 3rd: the database is the source of truth.** Configs keep the standard formats (agents in `.md` with YAML header, workflows in JSON), but they are stored in the `configs` table and edited from the UI. Import and export `.md` / JSON on demand, without losing anything. No more folders nor `config_path`.
- validated `configs` carries the working version. When applied to an agent or a workflow, the server creates a frozen **snapshot** (`config_snapshots`). An agent stays on its snapshot until you apply. Each session knows exactly which version ran.
- validated To build in the UI: "This config has changed. Apply it to this agent?", with a button, agent by agent. It appears when the config's fingerprint no longer matches the agent's snapshot.
- validated Steps live in the workflow's JSON, each with a stable key (`step_key`, e.g. `summarize`). Settings, secrets and sessions target this key.
- validated Editing the config changes nothing until applied: the instance runs on its snapshot. On apply, the server validates the JSON, flags removed steps whose settings become orphaned, then creates the new snapshot. The log records who applied it, the old and the new fingerprint. What changed is read by comparing the two snapshots.
- validated Skills: no snapshot nor version (Claude Code and others do not version them). The log records each skill read (name + fingerprint) and each edit (`skill_edit`).
- validated Agent drafts: the agent goes through a server tool that creates a `configs` row with `status = draft`. Only you promote it to `active`. No more `drafts/` folder.
- validated Security is enforced by the server, never by the prompt. The prompt is the client, and security is not entrusted to the client.
- validated Event log (for the user, in the database) separate from technical logs (for us, in files). The log will have a trace identifier on each event and will be partitioned by month.

### configs

validated

The reusable config (the "Dev" model), the source of truth. One config can give several agents. Workspace level. Each modification is logged (who, old and new fingerprint).

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Its workspace |
| id | uuid | Primary key |
| kind | text | `agent` or `workflow` (back: no more path to derive it) |
| name | text | E.g. "Dev" |
| status | text | `draft` (proposed by an agent) or `active` |
| content | text | The `.md` or the JSON, working version, exportable as is |
| content_hash | text | Fingerprint, compared to the instances' snapshot |
| archived_at | timestamptz | Archived config |

### config_snapshots

validated

Frozen copy of a config, taken when applied to an agent or a workflow. Never modified. Two instances on the same content share the same snapshot (same fingerprint). The type is read on the config.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Its workspace |
| id | uuid | Primary key |
| config_id | uuid | The origin config |
| content_hash | text | Content fingerprint, to detect a change |
| content | text | The content as is, header included |

### agents

validated

The real agent, unique in the workspace, member of one or several channels. Its settings (model, caps) come from the `settings` cascade.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Its workspace |
| id | uuid | Primary key |
| config_id | uuid | The config it follows, e.g. "Dev" |
| config_snapshot_id | uuid | The snapshot it applies |
| name | text | E.g. "Dev of project X" |
| status | text | `active`, `paused` |
| archived_at | timestamptz | Archived agent |

### workflows

validated

Same principle as `agents`: a JSON config in the database that is the source of truth, an applied snapshot, and the instance attached to a single agent.

## Block 3 · Triggers and sessions

Taken from the validated functional architecture (app map, section 8).

- validated Dec 8th **`trace_id` is a correlation label, not a foreign key**: one uuid generated at the root session, copied as-is into every child session (`parent_session_id`) and every `events` row. "Everything that happened for this matter" = `WHERE trace_id = $1`.
- validated Dec 14th **Time comes from `created_at`, never from an identifier.** The timestamp inside a uuid v7 exists to avoid collisions, not to order rows. And `now()` is the transaction start, so rows appended in the same transaction share it: the transcript's order is its array position, and a thread listing tie-breaks on the id only for determinism, never as a date.
- validated Dec 14th **A session is anchored on a thread when the wake provides one.** A mention always does: it is either a thread or a message in a thread, so the session is anchored at birth and nothing has to be chosen. `thread_root_id` and `channel_id` are therefore nullable, and only for **automatic wakes** (cron, webhook, a launch from the agents screen): such a session is born without a destination, and its first task, written in its prompt, is to determine where it works. The columns are NOT NULL for everything else.
- validated **A session always ends by publishing**, even a bare "workflow X done", in the same transaction as `status = 'done'`. Silence is not an outcome: a verification agent reports the state of its check. A session that ends a turn with text and still has no thread gets one reminder turn, then `failed(missing_destination)`. December 17th: the publication is the `publish` tool, called before the execution ends; an execution that published nothing gets one reminder turn, then `failed(missing_destination)`.
- validated Dec 17th **One execution publishes one message, and no character limit.** A second `publish` call in the same execution is answered with an error result, not a second message: an execution says one thing, so the model never splits an answer into paragraphs. The message has no size cap - an audit of ten findings has to fit in it - and concision is asked for by the prompt and the tool description, never enforced by a limit. A cap would lose the deliverable somebody asked for; files and pages will carry the long forms later, as a complement, not a replacement.
- validated Dec 14th **The prompt describes, the tools address.** The system prompt says where the session publishes in words (`#infra, thread started by romain`), and no one has to resolve that text: the session row already carries `channel_id` and `thread_root_id`, so the publish tool writes into its own thread without an argument and the code, never the model, follows the relations. Sixteen threads with the same title in one channel therefore change nothing. A model that must actually choose where it works - the automatic wake - gets the identifiers from tool results (`list_channels` returns `id` and `name`, `open_thread(channel_id, title)` returns what it created), never from the prompt. Output has two shapes in beta: publish in my thread, or publish in a channel with a `channel_id` that came from a tool. Writing in someone else's thread does not exist.
- validated Dec 14th **The system prompt is assembled at every turn, and that is safe.** No provider rejects a request because the instructions changed: every call is stateless. What a change costs is the prompt cache, which is keyed on the prefix, so a mission edit means one full re-read of the transcript. The rule that follows: the assembly must be deterministic between turns, no timestamps nor volatile ids, so that only a real change (a new mission, the session acquiring its thread) causes a miss. The fingerprint of the assembled prompt goes into the `model.call` event, never its text. December 17th: the instructions are assembled **once**, before the first execution, and stored on `agent_sessions.system_prompt` — see the next entry.
- validated Dec 17th **A session keeps the instructions it was born with.** `agent_sessions.system_prompt` holds the frozen text — `You are the agent <@uuid>, named "…".`, the mission, the publish rule, the mention rule — written once before the first execution and never rewritten. Editing an agent's mission or description must not re-instruct a session that already exists: the model would hold a conversation started under other instructions, which is exactly the incoherence we want to avoid, and the stored text is what makes transcript + prompt auditable together later. The consequence is explicit: an edit reaches **new** sessions only; a change that must reach an existing session travels as an entry in its transcript (visible, dated, ordered), not as a mutation of the system prompt. The fingerprint of the stored text rides in the `session.started` event, so an execution can be correlated with the instructions it ran under without logging the prompt itself. **The destination line is not frozen**: it is context derived from the session row (`You work in #channel, thread … started by user <@uuid>`), appended at each turn, because a session born without a thread must be able to acquire one — freezing it would break the automatic wake. The tools list is not frozen either: it travels in the `tools` field of the request, not in the system text.
- validated Dec 14th, modified 2026-12-30 **`waiting_user` survives a restart.** Its pending call is in the transcript, so there is nothing to re-ask: the desktop re-renders the question from the session, and the answer appends the result then wakes an execution, which drains and calls the provider like any other turn. `running` does not survive a restart of the process that held it: mono-process it was marked `failed(interrupted)` at boot, with its unanswered calls closed by error results. **Revision 2026-12-30** (durable queue + leases, see [architecture-execution.md](./architecture-execution.md)): a `running` session with a **fresh lease** is left alone (another worker owns it); a `running` session with an **expired lease** is **re-enqueued (replay)** rather than `failed(interrupted)` — replay triggers only on infra interruption (worker crash, deploy), never on self-failed executions, and is bounded by a poison pill (max 3 replays, `replay_attempts`, checked at claim time). **Amendment 2026-12-30 (N=1)**: before the worker role exists (roadmap step 4), boot reconcile keeps the previous fail-all behavior — every `running` session is marked `failed(interrupted)` at boot, regardless of lease freshness; the fresh-lease-leave rule above activates only when multiple processes can hold leases (step 4+, active since PR #58). **Status 2026-12-31**: replay-as-re-enqueue and poison-pill enforcement are **active since PR #61** (roadmap step 6) — the poison budget is **per execution** (`replay_attempts` resets at each arm; `FACTORY_MAX_REPLAYS`, default 3). A session is never `queued` — what waits for its turn is an *input*, in `pending_inputs` (Dec 16th: the status is gone, the transaction that commits an input writes `running` and enqueues the wake in the same transaction). There is no "inactive" status — a session with nothing in flight is `done` (or `cancelled`), and that is all.
- validated `triggers` only contains **configured** triggers: schedule, webhook, connector event. A mention in a message, the end of a child workflow or a manual retry wake an agent directly: the trigger appends to the session's `pending_inputs` like any other input, so the *source* lives on the queued entry rather than on the session (December 14th: no `source_message_id` nor `trigger_id` column).
- validated **Open connectors.** A connector (Gmail, Google Calendar, LinkedIn, X, an MCP server…) is a code module that declares its *events* (inputs) and its *actions* (outputs). The catalog is in code, not in the database: adding a connector = zero migrations.
- validated `connections`: a connected account (your Google Calendar), connected once, usable as input **and** output. A trigger listens to an event of the connection (`event_key`); an agent calls an action of the same connection as a tool (`action_key`, logged). Nothing is duplicated. Attached to the workspace or to an agent (modified Dec 7th).
- validated Dec 14th **The `runs` table is gone: the session is the execution unit.** One row carrying a status, an error and a trace, per agent per thread, instead of a state row per wake-up. It holds because the invariant is hard: **one execution at a time per session**, so a second row would carry nothing the session does not already carry. Letta keeps `runs` because an agent there can run several executions concurrently; we queue instead. Concurrency inside one execution (several tool calls in a single turn) belongs to the session. When workflows land, a workflow execution is a session too, and the deferred `workflow_id` / `config_snapshot_id` land there.
- validated Session statuses: `running`, `waiting_user`, `done`, `failed`, `cancelled` (`waiting_validation` renamed Dec 14th: what waits is not a validation, it is a human). They are machine states, the same for every member of the thread, and there is no "idle": nothing tracks reading, since an agent always publishes its conclusion in the thread. A turn that ends is `done`, even when the agent ends it with a question in prose. A failure is not a separate status: `failed` + `error_code` (e.g. `provider_down`, `budget_exceeded`, `session.replay_exhausted` — the poison pill of the execution lease, PR #61) and `error_message`; the UI's "Retry" starts a new execution on the same session.
- validated Dec 14th **A session keeps its transcript across wake-ups**, so its status describes the *current* execution and the per-attempt trace lives in `events` (`session.started`, `session.failed`, `model.call`, `tool.call`). A session waiting on a tool stays `running`; `waiting_user` is only for a call that needs a human.
- validated Dec 14th, modified 2026-12-30 **No fencing token** (mono-process): a session never starts an execution while a call is in flight, so a stale result cannot exist. The rule is *wait for the in-flight result, then append the queued message*. A result whose call is not pending in the transcript is rejected, and a session that restarts with a pending call closes it with an error result before its next turn — the provider refuses a call without a result. **Revision 2026-12-30**: valid only mono-process. At N workers, fencing via `execution_id` is required — finish is guarded by `WHERE execution_id = $my_exec`, so a late finish from a dead worker can never overwrite a newer execution. See [architecture-execution.md](./architecture-execution.md).
- validated 2026-12-30, amended 2026-12-31 **Execution lease columns on `agent_sessions`** (additive migration, documented here first; status: done — migration 1020, PR #57 — see [architecture-execution.md](./architecture-execution.md)): `execution_id` (uuid, identifies the current execution, set at claim, checked at finish), `lease_owner` (uuid, the worker instance holding the lease), `lease_expires_at` (timestamptz, heartbeated every 5–10 s during execution, TTL 30 s), `replay_attempts` (int, poison pill: max 3 replays **per execution** checked at claim time — enforcement done, PR #61; `FACTORY_MAX_REPLAYS`, the budget resets at each arm). Claim (amended 2026-12-31, PR #58, owner-validated): the writing transaction arms the row (`running` + `execution_id`) in the same transaction as the enqueue; claim then adopts a lease-less `running` row, hands over an expired-lease `running` row keeping the **same** `execution_id` (a relay relays the execution, it is not a new one), refuses a fresh-lease row, and deletes as stale any job finding an **idle** row (no execution starts — a stop or finish happened in between). The pgmq visibility timeout is only the redelivery mechanism; the DB lease is the single arbiter against double execution. These columns are engine state, never displayed raw: the UI keeps reading `status` + `error_code`.
- validated `run_steps` is removed with `runs`: it only existed to resume a failed run at its step, and an interrupted session is `failed`, not resumed.
- validated **A session is a state, not a log.** It contains no detail: the detail is in its transcript (what the provider read) and in `events` (what it cost and what was decided). Like a ticket (its current status) and its activity history.
- validated **No separate counter: we sum the log** (like Nod, Romain's idea). Each model call is a log event with its cost. The circuit breaker sums the current month for the relevant key (`connection_id` noted in `data`) on the partial index of model calls (see block 7), and the monthly partitioning limits the read to the current month. A single source, nothing to keep in sync. We will only add counters (LiteLLM-style) if a measurement shows it is too slow.
- validated **Reservation before the call** (Nod and LiteLLM): `budget_reservations`, small living table. Before a call, the engine reserves the maximum estimated cost; the circuit breaker counts log + ongoing reservations; the row is deleted as soon as the real cost is in the log. Two parallel sessions cannot exceed the cap together.
- review Romain will do a global review of the model once all blocks are laid out.
- validated modified 2026-12-30 **The durable queue keeps its own schema: pgmq** (Postgres extension, pinned version, queried via raw sqlx — all calls isolated in `crates/api/src/queue.rs`, see [architecture-execution.md](./architecture-execution.md) D1), in its own Postgres schema, outside the business schema. `agent_sessions` is our business table, readable by the UI and the RLS; the pgmq schema is infrastructure, never read by the UI. It replaces the in-process wake queue (mpsc + dispatcher) — see [architecture-execution.md](./architecture-execution.md).

## Block 4 · Messaging, published state, memory

Taken from the validated architecture: Slack-like channels, threads, a mention wakes only the mentioned agent.

- validated modified Dec 7th `channels`, three kinds, like Discord: `category` (groups channels), `channel` = the channel you see (#dev, #general), placed in a category; `direct` = a private conversation between two or more members. The UI displays them differently.
- validated modified Dec 7th **No gateway to manage.** Two agents talk to each other in a common channel or in a direct conversation. No more strict rules between groups: an agent calling another agent goes through a tool, where a control will live if needed.
- validated modified Dec 7th `channel_members`: accounts and agents (one of the two per row). On a category, they are the default members of its public channels. RLS: you see a channel you are a member of, directly or via its category if it is public.
- validated Dec 8th **Threads are flat**: `messages.thread_root_id` self-references the root message; any root message (human or agent, e.g. a daily cron summary) can start a mission, and replies carry `thread_root_id`. A `parent_id` (reply-to-a-specific-message tree) is deferred until the need appears.
- validated Dec 8th **`messages.kind` is extensible**: `text` today; a voice note or any future kind adds a variant here, no migration. December 14th: `approval_request` and `approval_response` are gone, an approval is a pending tool call inside the agent's session. December 17th: `question` is the second kind, and `answer` never existed as a kind - a question keeps the answer it received in its own `payload.answer = {text, by, at}`, updated in place and pushed as `message_updated`, so the thread holds one trace of the exchange instead of two messages.
- validated Dec 8th **An agent message carries `session_id`** (the producing session; one session can publish several messages). A session holds state only, `events` audit only (usage, cost, decisions — never content). Messages are content, not the log: the log only notes that a message was posted, with its id. December 14th: `messages` is what the thread publishes, the agent's session is what the provider read (see the December 14th redesign).
- validated Dec 8th **No `mentions` table**: the text keeps the mention (`<@agent_id>`, like Slack and Discord — and `<#channel_id>` for a channel) and the server parses it on write to wake the agent (the waking entry, with its `message_id`, lands in `agent_sessions.pending_inputs`) and on read to highlight "my mentions". If the load ever needs a materialized mentions index, it is added later as an additive migration and backfilled by parsing `messages.body` — the table is a reconstructible index, never a source of truth.
- validated December 27th **One posting path, and a mention wakes only a member.** Every message — the human `post_message` endpoint, the `publish` tool, a `question` — is written through one shared service (`crates/api/src/messages.rs`): `post` runs inside the caller's transaction (channel check, insert, `message/posted` log event, mention wake), the wake job is enqueued (pgmq) in the same transaction as the message and executed by a worker that dequeues it (amended 2026-12-31, PR #58 — previously a post-commit dispatcher queue), and the WebSocket push travels through the LISTEN/NOTIFY fan-out (PR #60). Mention parsing therefore works identically for humans and agents. A mention wakes an agent only when it is an **effective member** of the channel — a direct `channel_members` row, or the parent category's row when the channel is public — the same predicate the read tools (`list_channels`, `list_threads`, `list_members`) are scoped by, one helper in `crates/api/src/membership.rs`. This applies to human posts too (behavior change: the mention of a non-member stays text and wakes nobody). At most **three** agent mentions per message wake agents, the first ones in order of appearance; the rest stay text. modified 2026-12-28 The cap is the `limits.max_agent_mentions` setting (seeded default 3, migration `1019` backfills existing workspaces), resolved from the settings rows at mention-parse time over the message's channel chain — channel, then category, then workspace; a hand-edited database without a resolvable row falls back to 3.
- validated `external_items`: raw content received from a connection (mail, page, webhook), readable only by `quarantine` sessions. Quarantine writes the typed extract into `extracted` (jsonb, imposed format, validated by the server); only that extract goes to other agents.
- removed Dec 7th ~~`permissions.accepted_senders`~~: no more boundary between groups, so no more sender allowlist.
- later `devices` (account, platform, push token) when we do mobile notifications.
- validated **The guardian judges actions, not messages.** Sending a message (`send_message`) is one action among others (`pay`, `send_email`, `create_ticket`…). The guardian looks at its nature and its target: a message in a channel it is a member of goes through, a payment asks for your approval. Its decisions go to the log, attached to the session.
- validated **Memory: `memories` table, one row per note** (Grok Bot style, but on your server; neither a single file like Nod, nor SQLite like OpenBot). Four levels: workspace, channel (modified Dec 7th, replaces group), agent, and you (`account_id`: name, timezone, preferences, readable by all your agents).
- validated Metadata inspired by Claude Code (`name`, `description`, type) and Nod (origin, sources, quote, expiration, archive reason). `origin`: `stated` (said by you), `inferred` (deduced by an agent), `external`. A note you edited (`edited_by_human_at`) can no longer be overwritten by an agent.
- validated An agent writes freely in its own memory and in that of a channel it is a member of, always via the server tool (controlled membership, secrets stripped, logged). At workspace and your levels, it proposes and you approve.
- validated A screen to view, correct or forget each note, and a `.md` export in Claude format.

## Block 5 · Circuit breakers and approvals

- validated **No approvals table.** A request is a pending tool call inside the agent's session, with the exact action, its target and a fingerprint; the session goes to `waiting_user`. The decision resolves that call (allow once, always allow, deny) and is bound to the fingerprint: if the call changes, the fingerprint no longer matches and the answer is rejected. "To process" = a call without a decision.
- validated Who can respond is a server rule, not a database constraint: the decision carries its author (account or agent). In beta, only a human responds; we can open it to an orchestrator later without a migration.
- validated **Permission rules in `settings`** (key `permissions.rules`, list of action + resource + `allow` / `deny` / `ask`), so with the cascade and without an extra table. Inspired by opencode. An agent can never write them.
- validated **Guardian mode (December 3rd)**: setting `permissions.guard_mode`, set at workspace level and inherited by category, channel then agent via the cascade. `safe`: it always asks. `auto`: the app filters, and "Always allow X" adds X to the allowlist, which is simply an `allow` rule in `permissions.rules` (no extra table). `bypass`: everything goes through, except critical irreversible actions, always forced by the code flags.
- validated No fine-grained tool choice at agent creation in beta: the guardian mode decides.
- validated Approval buttons: **Allow once**, **Always allow**, **Deny**. Only "always" writes a rule (`allow`). The rest goes through the guardian, which denies or asks. If it proves unreliable in practice, we will add `ask` / `deny` (a simple value in the jsonb, no migration).
- validated **Serious cases are forced by code, not by the guardian's judgment.** Each action declared by a connector carries its flags (like MCP tool annotations): irreversible, paid, speaks in your name, outbound. A third-party tool action without flags is treated as dangerous: always requires approval.
- validated Dec 14th **The guardian reads the call, not only the tool**: a static flag cannot tell `ls` from `rm -rf`, so the decision takes the arguments into account; the flags remain a first filter, not the decision.
- validated **Circuit breakers without a table.** Caps are settings (delegations, sub-agent depth, replies between agents). The engine checks before each action: spend from the log, counters from `agent_sessions` and `messages`. modified 2026-12-03 The budget is a monthly cap **per API key**, optional column `connections.monthly_budget_cap` (empty by default), not a setting: it belongs to the key, not to a channel nor to an agent. Budgets per workflow or per run: after beta. When a circuit breaker trips: run in `failed` + `error_code` (`budget_exceeded`, `too_many_replies`…) + notification. modified 2026-12-27 `limits.monthly_budget` is nonetheless catalogued as a setting (full workspace → step chain, no default = no cap): it caps the **workspace's** monthly spend across all keys, while `connections.monthly_budget_cap` caps each **API key** — two caps on different axes, the engine enforces both, whichever trips first.
- validated **Setting families by key prefix**: `agent.*`/`workflow.*`/`step.*` (model and key reference per level), `limits.*` (circuit breakers), `permissions.*` (rules), etc. The catalog in code (modified 2026-12-27: the Rust registry in `crates/shared`, not Zod) gives each key its family, type, default value and merge behavior: most take the most specific value, `permissions.rules` sums the rules of all levels.

## Block 6 · Providers and models

- validated No providers table: a provider is a row of `connections` with `kind = model_provider` (Gmail, Calendar… have `kind = app`). The model gateway only reads providers, agent tools only apps.
- validated One connector per way of connecting: API key (`anthropic_api`, `openai_api`, paid per token) or subscription via SDK (`claude_code`, `codex`). With a subscription, the log records tokens and an estimated cost; no cap on the app side, the limit is the subscription's (`monthly_budget_cap` empty).
- validated Model list and pricing in the provider's code module; model choice via the per-level `agent.model`/`agent.key` settings (modified 2026-12-27: per-level keys instead of `models.*`, cascade step → workflow → executing agent, model and key reference resolved as a coherent pair from the same rank; catalogued but not yet plugged — the engine still reads the `agents.model` column until the plugging chantier). modified 2026-12-31 **plugged** (docs/design-model-plugging.md, migration `1021`): the engine resolves the pair over the session's chain, the columns are dropped, `model.unset` is the explicit error when no pair resolves.
- at implementation Read each subscription's terms of use, provider by provider. Plug the guardian onto the SDK hooks (Claude Agent SDK: `canUseTool`, hooks, allowed tools; Codex to check).

## Block 7 · Global log

- validated `events` table, append-only, without secrets: `tenant_id` (the workspace), `channel_id`, author (`actor_account_id` or `actor_agent_id`), `trace_id`, `session_id`, `category`, `type`, `data` (jsonb), `created_at`.
- validated Native Postgres partitioning by month on `created_at` (no extra column, transparent to the code). A query for the month only reads that month; archiving an old month = detaching its partition.
- validated `category` + `type` without repetition (`model` + `call`). The `model.call` format exists only in the API and the code.
- validated 2026-12-30 The execution lifecycle logs itself: `session/queued`, `session/dequeued`, `session/started`, `session/finished`, `session/recovering` (queue wait = dequeued − queued, execution duration = finished − started; the p50/p95/p99 tune the lease TTL, heartbeat and visibility-timeout constants). No separate counters: we sum the log. See [architecture-execution.md](./architecture-execution.md).
- validated Tokens, cost and model stay in `data`. Partial index (workspace, date) limited to `category = model` for the circuit breakers. If it is ever slow: generated column from the jsonb, or a dedicated table filled from the log, without losing anything.

## Global review

Romain's answers of December 1st reported on each row. Review closed on December 1st (history: the lines talking about groups are replaced by the December 7th redesign); next step after a few weeks of usage: log analysis.

### Inconsistencies to fix on the page

| No. | Finding | Proposal |
| --- | --- | --- |
| R1 | The block 3 intro says "everything is proposed", while most points are validated. | Fix the text. applied |
| R2 | The "No separate counter" point talks about an index that contains the cost, while block 7 keeps the cost in `data` with a partial index. | Align with block 7. applied |
| R3 | The setting key examples (`default_model`, `monthly_budget`) do not follow the validated prefixes (`models.default`, `limits.monthly_budget`). | Rename the examples. applied |
| R4 | Block 2 still talks about "transmission" between groups, dropped in favor of direct messages. | Replace with "direct messages". applied |
| R19 | Block 4 said "LLM content lives only in `messages`" and block 5 carried approvals as `messages` kinds, while an agent now works in its own session and the thread is never sent to a provider. | Rewritten by the December 14th redesign: `messages` publishes, the session is what the provider reads, an approval is a pending call. applied |

### Gaps: what is missing from the model

| No. | Finding | Proposal |
| --- | --- | --- |
| R5 | The accepted-sender list ("the recipient accepts the sender" between groups) is stored nowhere. | Proposed: a `permissions.accepted_senders` setting at group or agent level, no table. applied, then removed by the Dec 7th redesign (no more group boundary) |
| R6 | Raw external content (mail, page, webhook), readable only by quarantine, and the typed extract it produces are not modeled. | Proposed: an `external_items` table (raw, source, connection) readable only by `quarantine` sessions; the typed extract in a jsonb column of the same row, validated by the server. applied |
| R7 | The push notification tokens of your devices (mobile) are stored nowhere. | Proposed: a small `devices` table (account, platform, push token). noted, later |
| R8 | Workflow drafts created by an agent (validated in the architecture): config folders are out of agents' reach, so where does the draft go? | Proposed: the agent goes through a server tool that writes into a `drafts/` folder; only you promote it to a real file. Since December 3rd: a config in `draft`. applied (local disk in beta) |
| R9 | Which version of a skill ran? Agents and workflows have their snapshot, not the skills read during a run. | Log the fingerprint of each skill read, and `skill_edit`; `skill` removed from snapshots. applied |

### Technical rules to specify

| No. | Finding | Proposal |
| --- | --- | --- |
| R10 | Setting uniqueness: with empty level columns, Postgres considers two empties as different, and would allow duplicates. | Use `UNIQUE NULLS NOT DISTINCT` (Postgres 15+). applied |
| R11 | Rows without a group (workspace events, connections, global settings, personal memory): who can read them? | Proposed: the UI (you) sees everything; an agent reads the workspace settings and memory and yours, but not the workspace events. applied |
| R12 | `mentions` had no `group_id`, unlike the convention. | Add `channel_id` (the message's). applied; the Dec 7th redesign turns it into `channel_id` instead of `group_id` |
| R13 | `run_steps` had neither primary key nor dates. | Add `id`, `started_at`, `ended_at`. applied; the table itself is removed on December 14th (no resume) |
| R14 | Exceptions to "we archive, we never delete": `settings`, `secrets` (removed), `budget_reservations` (living). | List them explicitly; everything else is archived. applied |
| R18 | Diagram: under `messages`, two relations seemed to go nowhere (reported by Romain). The "thread" loop links a message to its root message, in the same table. The links to the author (account or agent) and to the mentioned agent were missing. | Fixed: author and mentioned-agent links added. To re-check. applied |
| R15 | Base indexes: `(tenant_id, channel_id)` everywhere, `messages (channel_id, thread_root_id, created_at)`, active `agent_sessions` (partial index on status), full-text search (GIN) on `memories` and `messages`. | Validate the list. applied, to adjust with usage; updated Dec 7th: `group_id` became `channel_id` |
| R20 | Two writers can append to the same session: the run loop and a human piloting from the thread. A lost append is a lost message. | Append under `SELECT … FOR UPDATE` on the session row, never across a provider call; while a run is active the human's message queues and lands after the current tool result. applied (rule) |
| R21 | A session lives as long as its thread, so its context grows forever and every turn pays for it. | Not solved by trimming what the model gets: a tool returns less (Claude Code caps its Bash output at 30k characters, middle-truncated), then session compaction after beta; when it cannot fit, the provider errors and we surface `context_exceeded`. applied (rule) |

### Spotted duplicates

| No. | Finding | Proposal |
| --- | --- | --- |
| D1 | `settings` and `secrets` kept `actor_account_id`, already in the log on each modification. | Removed. applied |
| D2 | `config_snapshots.kind` repeated what the file path said. | Removed. Since December 3rd, `kind` lives on `configs` (no more path). applied |
| D3 | `tenant_id` / `channel_id` repeated everywhere. | Kept on purpose: RLS filters each row without a join. validated; updated Dec 7th: `group_id` became `channel_id` and `group_access_grants` is gone |

### Points left as "proposed" to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R16 | Author in two columns (`actor_account_id` / `actor_agent_id`, only one filled); composite foreign keys `(tenant_id, id)`; uuid v7 identifiers and `created_at` everywhere; key catalog in Zod; applying a workflow JSON (validation, orphaned settings flagged); `runs` and `run_steps` (both replaced by `agent_sessions` on December 14th); the durable queue in its own schema. | Validate in block or in part. validated; modified 2026-12-30: the queue technology is **pgmq** (Postgres extension, pinned version, raw sqlx client — see [architecture-execution.md](./architecture-execution.md) D1), not pg-boss (a Node.js library, incompatible with the Rust backend) — the decision "a durable queue in its own schema, outside the business tables" stands, see [architecture-execution.md](./architecture-execution.md) |
| R22 | "Idle" (the answer is already read) looked like a per-account state no column carried. | `session_reads` was considered and dropped on December 14th: an agent always publishes its conclusion in the thread, so the session is never "to read". removed |
| R23 | This page says there is no `mentions` table, but migration 1005 creates one, it points at `runs`, and nothing writes it: `wake_mentioned_agents` parses the body and inserts nothing (its doc comment claims otherwise). | Drop the table in the December 14th migration and parse on read; it is reconstructible from `messages.body` if a materialized index is ever needed. applied (decision) |
| R24 | How does a message typed while the agent is working reach it, without disabling the composer? | `pending_inputs`, drained at the tool-call boundary as a steer, in the same transaction as the tool results — the behaviour of Claude Code and Cursor; a per-message queue (Codex's Tab) later. applied |

### Pushed after beta, to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R17 | Allowlist between groups (`group_access_grants`), roles and permissions between humans, published state, `ask`/`deny` rules, multiple users per workspace, LiteLLM-style spend counters, semantic search (pgvector). | Confirm that none of this is missing from the beta. validated; `group_access_grants` removed by the Dec 7th redesign |
