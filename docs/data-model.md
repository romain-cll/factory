# Factory data model

Beta data model, built block by block with Romain. Postgres, `tenant_id` on every row, RLS as a safety net, archiving instead of deletion.

Legend: **validated** · *in discussion* · after beta

## Progress

1. **Foundation**: accounts, workspaces, categories and channels done
2. **Agents, workflows, steps** done
3. **Triggers and runs** done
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
- validated **Access goes through the channel** (`channel_members`). A public channel inherits its category's members plus its own; a private channel (`is_private`) accepts only its listed members. An agent reads only the channels it is a member of, its direct conversations, and its memory.
- validated **Removed**: `group_id` everywhere, group-based RLS, `visibility`, `group_access_grants`, `permissions.accepted_senders` and the "strict rules between groups". Content tables carry `channel_id` when they have one (`messages`, `mentions`, `runs`, `memories`, `events`).
- validated **Action security lives in the tools.** An agent can only do what its tools allow; calling another agent is a tool, and that is where controls will be added (e.g. a "sensitive" flag on a channel, after beta). We keep quarantine, the guardian, provenance and invisible secrets. DB safety net: the Postgres role of agents has no right to write to `settings` or `secrets`.
- accepted risk An agent that is a member of both a private and a public channel can pass info from one to the other (like Slack, Discord, OpenBot). If that becomes a problem: "sensitive" flag later.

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
  RUNS |o--o{ EXTERNAL_ITEMS : "quarantine"
  TRIGGERS |o--o{ RUNS : "started"
  AGENTS ||--o{ RUNS : "wake-up"
  RUNS |o--o{ RUNS : "parent"
  RUNS ||--o{ RUN_STEPS : "steps"
  RUNS ||--o{ BUDGET_RESERVATIONS : "reserves"
  WORKSPACES ||--o{ CHANNELS : "contains"
  CHANNELS |o--o{ CHANNELS : "parent category"
  CHANNELS |o--o{ RUNS : "started from"
  CHANNELS ||--o{ CHANNEL_MEMBERS : "members"
  CHANNELS ||--o{ MESSAGES : "contains"
  MESSAGES |o--o{ MESSAGES : "flat thread (thread_root_id)"
  RUNS ||--o{ MESSAGES : "answer posted by"
  ACCOUNTS |o--o{ MESSAGES : "writes"
  AGENTS |o--o{ MESSAGES : "writes"
  ACCOUNTS |o--o{ CHANNEL_MEMBERS : "member"
  AGENTS |o--o{ CHANNEL_MEMBERS : "member"
  CHANNELS |o--o{ MEMORIES : "channel memory"
  AGENTS |o--o{ MEMORIES : "agent memory"
  RUNS ||--o{ EVENTS : "log"
  WORKSPACES ||--o{ EVENTS : "log"
  ACCOUNTS |o--o{ MEMORIES : "personal memory"

  ACCOUNTS {
    uuid id PK
    text email UK
    text unique_username UK "unique handle, required at signup"
    text name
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
    uuid run_id FK "quarantine run"
  }
  RUNS {
    uuid tenant_id FK
    uuid channel_id FK "output channel, the answer is posted here"
    uuid thread_root_id FK "thread of the run, empty = channel level"
    uuid id PK
    uuid trace_id
    uuid parent_run_id FK
    text kind "agent, workflow, sub_agent, quarantine"
    uuid agent_id FK
    uuid workflow_id FK "empty = improvised"
    uuid config_snapshot_id FK
    uuid trigger_id FK
    uuid source_message_id FK "mention"
    text status
    text error_code
    text error_message
    bool resumable
    bool external_origin
    timestamptz started_at
    timestamptz ended_at
  }
  RUN_STEPS {
    uuid tenant_id FK
    uuid id PK
    uuid run_id FK
    text step_key
    text status
    text action_state "pending, done, unknown"
    bool critical
    timestamptz started_at
    timestamptz ended_at
  }
  BUDGET_RESERVATIONS {
    uuid tenant_id FK
    uuid run_id FK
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
    uuid run_id FK "producing run, empty = human"
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text kind "text, approval_request, approval_response"
    text body
    jsonb payload "action, target, fingerprint"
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
    uuid run_id FK
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text category "model, tool, guard, message..."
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
- validated Starter indexes, to adjust with usage: `(tenant_id, channel_id)` on content tables, `channel_members (agent_id)`, `messages (channel_id, thread_root_id, created_at)`, active `runs` (partial index on status), full text (GIN) on `memories` and `messages`.
- validated We keep the name `tenant_id` (usual RLS vocabulary); it points to `workspaces.id`. We repeat it on every row because RLS filters row by row without a join. For the rest, we only duplicate when useful.
- validated Identifiers are `uuid` v7 (sortable by date), and `created_at` on every table, omitted from the diagram.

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

One row = one value set at one level. The more level columns a row fills, the more specific it is. For a step, the engine reads its whole chain (step → workflow → agent → channel → category → workspace) in one query and keeps, for each key, the most specific value.

| Level | Columns filled | `models.default` |
| --- | --- | --- |
| workspace | tenant_id | Sonnet |
| Dev category | + channel_id (the category) | Opus |
| "summarize" step | + agent_id, workflow_id, step_key | Haiku |

Result: the "summarize" step runs on Haiku, the rest of the Dev category on Opus, everything else on Sonnet.

- validated Settings and secrets in two separate tables, built on the same principle, treated the same at all levels.
- validated An agent never modifies a setting or a secret. The agents' connection has no right to write to these tables. Only the UI, used by a person, writes. The builder can only propose.
- validated Explicit level columns (not a generic `target_type` + `target_id`), so the database checks that the target exists and belongs to the same workspace.
- validated The workspace level = a row without `channel_id` nor `agent_id`. modified Dec 7th A row targets either a category or a channel (`channel_id`), or an agent and below (`agent_id`, `workflow_id`, `step_key`), never both (CHECK). For a run, the origin channel counts before the category, and the agent before the channel.
- validated The list of possible keys and their format are defined in code (Zod), not in the database.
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
| key | text | E.g. `models.default`, `models.fallback`, `limits.monthly_budget` |
| value | jsonb | Validated by the key's Zod schema |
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
- validated `configs` carries the working version. When applied to an agent or a workflow, the server creates a frozen **snapshot** (`config_snapshots`). An agent stays on its snapshot until you apply. Each run knows exactly which version ran.
- validated To build in the UI: "This config has changed. Apply it to this agent?", with a button, agent by agent. It appears when the config's fingerprint no longer matches the agent's snapshot.
- validated Steps live in the workflow's JSON, each with a stable key (`step_key`, e.g. `summarize`). Settings, secrets and runs target this key.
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

## Block 3 · Triggers and runs

Taken from the validated functional architecture (app map, section 8).

- validated Dec 8th **`trace_id` is a correlation label, not a foreign key**: one uuid generated at the root run, copied as-is into every child run (`parent_run_id`) and every `events` row. "Everything that happened for this matter" = `WHERE trace_id = $1`.
- validated Dec 8th **A run belongs to a thread** (`runs.thread_root_id`, taken from the source message; empty = channel level). Triggers carry **no output config**: they are pure input events. The output channel is chosen by the workflow/mission (the channel where the request was made, or the agent's default channel as fallback). Every run ends by posting an output message in its channel — even a bare "workflow X done" — in the same transaction as `status = 'done'`. `runs.channel_id` becomes NOT NULL once every run has an output channel.
- validated `triggers` only contains **configured** triggers: schedule, webhook, connector event. A mention in a message, the end of a child workflow or a manual retry start a run directly: the run keeps its source (`trigger_id`, `source_message_id` or `parent_run_id`).
- validated **Open connectors.** A connector (Gmail, Google Calendar, LinkedIn, X, an MCP server…) is a code module that declares its *events* (inputs) and its *actions* (outputs). The catalog is in code, not in the database: adding a connector = zero migrations.
- validated `connections`: a connected account (your Google Calendar), connected once, usable as input **and** output. A trigger listens to an event of the connection (`event_key`); an agent calls an action of the same connection as a tool (`action_key`, logged). Nothing is duplicated. Attached to the workspace or to an agent (modified Dec 7th).
- validated `runs`: one row per wake-up. Child workflows, sub-agents and quarantine are runs attached to the parent, under the same `trace_id`. Empty `workflow_id` = improvised workflow.
- validated Run statuses: `queued`, `running`, `waiting_validation`, `done`, `failed`, `cancelled`. A failure is not a separate status: `failed` + `error_code` (e.g. `provider_down`, `budget_exceeded`), `error_message` (human-readable label) and `resumable` (the UI shows "Retry", resuming at the step).
- validated `run_steps`: each completed step is marked, to resume at the step after a failure. An action carries its state (`pending`, `done`, `unknown`) and its criticality.
- validated **`runs` is a state, not a log.** One row per wake-up, updated as it goes (queued, running, waiting for validation, done…). The engine uses it to resume, pause, and show what is running. It contains no detail: the detail is in the log, whose every event points to its `run_id`. Like a ticket (its current status) and its activity history.
- validated **No separate counter: we sum the log** (like Nod, Romain's idea). Each model call is a log event with its cost. The circuit breaker sums the current month for the relevant key (`connection_id` noted in `data`) on the partial index of model calls (see block 7), and the monthly partitioning limits the read to the current month. A single source, nothing to keep in sync. We will only add counters (LiteLLM-style) if a measurement shows it is too slow.
- validated **Reservation before the call** (Nod and LiteLLM): `budget_reservations`, small living table. Before a call, the engine reserves the maximum estimated cost; the circuit breaker counts log + ongoing reservations; the row is deleted as soon as the real cost is in the log. Two parallel runs cannot exceed the cap together.
- review Romain will do a global review of the model once all blocks are laid out.
- validated pg-boss keeps its own queue in its own schema. `runs` is our business table, readable by the UI and the RLS.

## Block 4 · Messaging, published state, memory

Taken from the validated architecture: Slack-like channels, threads, a mention wakes only the mentioned agent.

- validated modified Dec 7th `channels`, three kinds, like Discord: `category` (groups channels), `channel` = the channel you see (#dev, #general), placed in a category; `direct` = a private conversation between two or more members. The UI displays them differently.
- validated modified Dec 7th **No gateway to manage.** Two agents talk to each other in a common channel or in a direct conversation. No more strict rules between groups: an agent calling another agent goes through a tool, where a control will live if needed.
- validated modified Dec 7th `channel_members`: accounts and agents (one of the two per row). On a category, they are the default members of its public channels. RLS: you see a channel you are a member of, directly or via its category if it is public.
- validated Dec 8th **Threads are flat**: `messages.thread_root_id` self-references the root message; any root message (human or agent, e.g. a daily cron summary) can start a mission, and replies carry `thread_root_id`. A `parent_id` (reply-to-a-specific-message tree) is deferred until the need appears.
- validated Dec 8th **`messages.kind` is extensible**: `text`, `approval_request`, `approval_response` today; a voice note or any future kind adds a variant here, no migration.
- validated Dec 8th **LLM content lives only in `messages`**: each agent message carries `run_id` (the producing run; one run can post several messages). `runs` holds state only, `events` audit only (usage, cost, decisions — never content). Messages are content, not the log: the log only notes that a message was posted, with its id.
- validated Dec 8th **No `mentions` table**: the text keeps the mention (`<@agent_id>`, like Slack and Discord) and the server parses it on write to wake the agent (`runs.source_message_id` records the waking message) and on read to highlight "my mentions". If the load ever needs a materialized mentions index, it is added later as an additive migration and backfilled by parsing `messages.body` — the table is a reconstructible index, never a source of truth.
- validated `external_items`: raw content received from a connection (mail, page, webhook), readable only by `quarantine` runs. Quarantine writes the typed extract into `extracted` (jsonb, imposed format, validated by the server); only that extract goes to other agents.
- removed Dec 7th ~~`permissions.accepted_senders`~~: no more boundary between groups, so no more sender allowlist.
- later `devices` (account, platform, push token) when we do mobile notifications.
- validated **The guardian judges actions, not messages.** Sending a message (`send_message`) is one action among others (`pay`, `send_email`, `create_ticket`…). The guardian looks at its nature and its target: a message in a channel it is a member of goes through, a payment asks for your approval. Its decisions go to the log, attached to the run.
- validated **Memory: `memories` table, one row per note** (Grok Bot style, but on your server; neither a single file like Nod, nor SQLite like OpenBot). Four levels: workspace, channel (modified Dec 7th, replaces group), agent, and you (`account_id`: name, timezone, preferences, readable by all your agents).
- validated Metadata inspired by Claude Code (`name`, `description`, type) and Nod (origin, sources, quote, expiration, archive reason). `origin`: `stated` (said by you), `inferred` (deduced by an agent), `external`. A note you edited (`edited_by_human_at`) can no longer be overwritten by an agent.
- validated An agent writes freely in its own memory and in that of a channel it is a member of, always via the server tool (controlled membership, secrets stripped, logged). At workspace and your levels, it proposes and you approve.
- validated A screen to view, correct or forget each note, and a `.md` export in Claude format.

## Block 5 · Circuit breakers and approvals

- validated **No approvals table.** A request is a thread message (`kind = approval_request`) with the exact action, its target and a fingerprint in `payload`; the run goes to `waiting_validation`. The response is an `approval_response` message that targets this request. If the action changes, the fingerprint no longer matches and it is rejected. "To process" = requests without a response.
- validated Who can respond is a server rule, not a database constraint: the response carries its author (account or agent). In beta, only a human responds; we can open it to an orchestrator later without a migration.
- validated **Permission rules in `settings`** (key `permissions.rules`, list of action + resource + `allow` / `deny` / `ask`), so with the cascade and without an extra table. Inspired by opencode. An agent can never write them.
- validated **Guardian mode (December 3rd)**: setting `permissions.guard_mode`, set at workspace level and inherited by category, channel then agent via the cascade. `safe`: it always asks. `auto`: the app filters, and "Always allow X" adds X to the allowlist, which is simply an `allow` rule in `permissions.rules` (no extra table). `bypass`: everything goes through, except critical irreversible actions, always forced by the code flags.
- validated No fine-grained tool choice at agent creation in beta: the guardian mode decides.
- validated Approval buttons: **Allow once**, **Always allow**, **Deny**. Only "always" writes a rule (`allow`). The rest goes through the guardian, which denies or asks. If it proves unreliable in practice, we will add `ask` / `deny` (a simple value in the jsonb, no migration).
- validated **Serious cases are forced by code, not by the guardian's judgment.** Each action declared by a connector carries its flags (like MCP tool annotations): irreversible, paid, speaks in your name, outbound. A third-party tool action without flags is treated as dangerous: always requires approval.
- validated **Circuit breakers without a table.** Caps are settings (delegations, sub-agent depth, replies between agents). The engine checks before each action: spend from the log, counters from `runs` and `messages`. modified 2026-12-03 The budget is a monthly cap **per API key**, optional column `connections.monthly_budget_cap` (empty by default), not a setting: it belongs to the key, not to a channel nor to an agent. Budgets per workflow or per run: after beta. When a circuit breaker trips: run in `failed` + `error_code` (`budget_exceeded`, `too_many_replies`…) + notification.
- validated **Setting families by key prefix**: `models.*` (default model, fallback), `limits.*` (circuit breakers), `permissions.*` (rules), etc. The catalog in code (Zod) gives each key its family, type, default value and merge behavior: most take the most specific value, `permissions.rules` sums the rules of all levels.

## Block 6 · Providers and models

- validated No providers table: a provider is a row of `connections` with `kind = model_provider` (Gmail, Calendar… have `kind = app`). The model gateway only reads providers, agent tools only apps.
- validated One connector per way of connecting: API key (`anthropic_api`, `openai_api`, paid per token) or subscription via SDK (`claude_code`, `codex`). With a subscription, the log records tokens and an estimated cost; no cap on the app side, the limit is the subscription's (`monthly_budget_cap` empty).
- validated Model list and pricing in the provider's code module; model choice via the `models.*` settings (default, fallback, cascading).
- at implementation Read each subscription's terms of use, provider by provider. Plug the guardian onto the SDK hooks (Claude Agent SDK: `canUseTool`, hooks, allowed tools; Codex to check).

## Block 7 · Global log

- validated `events` table, append-only, without secrets: `tenant_id` (the workspace), `channel_id`, author (`actor_account_id` or `actor_agent_id`), `trace_id`, `run_id`, `category`, `type`, `data` (jsonb), `created_at`.
- validated Native Postgres partitioning by month on `created_at` (no extra column, transparent to the code). A query for the month only reads that month; archiving an old month = detaching its partition.
- validated `category` + `type` without repetition (`model` + `call`). The `model.call` format exists only in the API and the code.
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

### Gaps: what is missing from the model

| No. | Finding | Proposal |
| --- | --- | --- |
| R5 | The accepted-sender list ("the recipient accepts the sender" between groups) is stored nowhere. | Proposed: a `permissions.accepted_senders` setting at group or agent level, no table. applied, then removed by the Dec 7th redesign (no more group boundary) |
| R6 | Raw external content (mail, page, webhook), readable only by quarantine, and the typed extract it produces are not modeled. | Proposed: an `external_items` table (raw, source, connection) readable only by `quarantine` runs; the typed extract in a jsonb column of the same row, validated by the server. applied |
| R7 | The push notification tokens of your devices (mobile) are stored nowhere. | Proposed: a small `devices` table (account, platform, push token). noted, later |
| R8 | Workflow drafts created by an agent (validated in the architecture): config folders are out of agents' reach, so where does the draft go? | Proposed: the agent goes through a server tool that writes into a `drafts/` folder; only you promote it to a real file. Since December 3rd: a config in `draft`. applied (local disk in beta) |
| R9 | Which version of a skill ran? Agents and workflows have their snapshot, not the skills read during a run. | Log the fingerprint of each skill read, and `skill_edit`; `skill` removed from snapshots. applied |

### Technical rules to specify

| No. | Finding | Proposal |
| --- | --- | --- |
| R10 | Setting uniqueness: with empty level columns, Postgres considers two empties as different, and would allow duplicates. | Use `UNIQUE NULLS NOT DISTINCT` (Postgres 15+). applied |
| R11 | Rows without a group (workspace events, connections, global settings, personal memory): who can read them? | Proposed: the UI (you) sees everything; an agent reads the workspace settings and memory and yours, but not the workspace events. applied |
| R12 | `mentions` had no `group_id`, unlike the convention. | Add `channel_id` (the message's). applied; the Dec 7th redesign turns it into `channel_id` instead of `group_id` |
| R13 | `run_steps` had neither primary key nor dates. | Add `id`, `started_at`, `ended_at`. applied |
| R14 | Exceptions to "we archive, we never delete": `settings`, `secrets` (removed), `budget_reservations` (living). | List them explicitly; everything else is archived. applied |
| R18 | Diagram: under `messages`, two relations seemed to go nowhere (reported by Romain). The "thread" loop links a message to its root message, in the same table. The links to the author (account or agent) and to the mentioned agent were missing. | Fixed: author and mentioned-agent links added. To re-check. applied |
| R15 | Base indexes: `(tenant_id, channel_id)` everywhere, `messages (channel_id, thread_root_id, created_at)`, active `runs` (partial index on status), full-text search (GIN) on `memories` and `messages`. | Validate the list. applied, to adjust with usage; updated Dec 7th: `group_id` became `channel_id` |

### Spotted duplicates

| No. | Finding | Proposal |
| --- | --- | --- |
| D1 | `settings` and `secrets` kept `actor_account_id`, already in the log on each modification. | Removed. applied |
| D2 | `config_snapshots.kind` repeated what the file path said. | Removed. Since December 3rd, `kind` lives on `configs` (no more path). applied |
| D3 | `tenant_id` / `channel_id` repeated everywhere. | Kept on purpose: RLS filters each row without a join. validated; updated Dec 7th: `group_id` became `channel_id` and `group_access_grants` is gone |

### Points left as "proposed" to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R16 | Author in two columns (`actor_account_id` / `actor_agent_id`, only one filled); composite foreign keys `(tenant_id, id)`; uuid v7 identifiers and `created_at` everywhere; key catalog in Zod; applying a workflow JSON (validation, orphaned settings flagged); `runs` and `run_steps`; pg-boss in its own schema. | Validate in block or in part. validated |

### Pushed after beta, to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R17 | Allowlist between groups (`group_access_grants`), roles and permissions between humans, published state, `ask`/`deny` rules, multiple users per workspace, LiteLLM-style spend counters, semantic search (pgvector). | Confirm that none of this is missing from the beta. validated; `group_access_grants` removed by the Dec 7th redesign |
