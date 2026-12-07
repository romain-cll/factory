# Factory data model

Beta model, built block by block with Romain. Postgres, `tenant_id` on every row, RLS as a safety net, archiving instead of deletion.

validated in discussion · after beta

## Progress

1. **Foundation**: accounts, workspaces, groups done
2. **Agents, workflows, steps** done
3. **Triggers and runs** done
4. **Messaging (channels, threads, mentions), published state, group memory** done
5. **Cascading settings, circuit breakers, approvals** done
6. **Providers, models, secrets** done
7. **Global log** done
8. **Global review** done

## Diagram

```mermaid
erDiagram
  ACCOUNTS ||--o{ WORKSPACE_MEMBERS : "belongs via"
  WORKSPACES ||--o{ WORKSPACE_MEMBERS : "gathers"
  WORKSPACES ||--o{ GROUPS : "contains"
  GROUPS ||--o{ GROUP_ACCESS_GRANTS : "opens to (later)"
  WORKSPACES ||--o{ SETTINGS : "settings"
  GROUPS |o--o{ SETTINGS : "group level"
  WORKSPACES ||--o{ SECRETS : "secrets"
  GROUPS |o--o{ SECRETS : "group level"
  WORKSPACES ||--o{ CONFIGS : "configs"
  CONFIGS ||--o{ CONFIG_SNAPSHOTS : "versions"
  CONFIGS ||--o{ AGENTS : "template of"
  CONFIGS ||--o{ WORKFLOWS : "template of"
  CONFIG_SNAPSHOTS ||--o{ AGENTS : "applied version"
  GROUPS ||--o{ AGENTS : "contains"
  CONFIG_SNAPSHOTS ||--o{ WORKFLOWS : "applied version"
  AGENTS ||--o{ WORKFLOWS : "runs"
  AGENTS ||--o{ TRIGGERS : "woken by"
  WORKSPACES ||--o{ CONNECTIONS : "connected accounts"
  CONNECTIONS |o--o{ TRIGGERS : "listens to"
  CONNECTIONS ||--o{ EXTERNAL_ITEMS : "receives"
  RUNS |o--o{ EXTERNAL_ITEMS : "quarantine"
  TRIGGERS |o--o{ RUNS : "launched"
  AGENTS ||--o{ RUNS : "wake-up"
  RUNS |o--o{ RUNS : "parent"
  RUNS ||--o{ RUN_STEPS : "steps"
  RUNS ||--o{ BUDGET_RESERVATIONS : "reserves"
  GROUPS ||--o{ CHANNELS : "contains"
  CHANNELS ||--o{ CHANNEL_MEMBERS : "members"
  CHANNELS ||--o{ MESSAGES : "contains"
  MESSAGES |o--o{ MESSAGES : "thread"
  MESSAGES ||--o{ MENTIONS : "mentions"
  ACCOUNTS |o--o{ MESSAGES : "writes"
  AGENTS |o--o{ MESSAGES : "writes"
  AGENTS ||--o{ MENTIONS : "is mentioned"
  ACCOUNTS |o--o{ CHANNEL_MEMBERS : "member"
  AGENTS |o--o{ CHANNEL_MEMBERS : "member"
  MENTIONS |o--o| RUNS : "wakes"
  GROUPS |o--o{ MEMORIES : "memory"
  RUNS ||--o{ EVENTS : "log"
  WORKSPACES ||--o{ EVENTS : "log"
  ACCOUNTS |o--o{ MEMORIES : "personal memory"

  ACCOUNTS {
    uuid id PK
    text email UK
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
  GROUPS {
    uuid tenant_id FK
    uuid id PK "= group_id"
    text name
    text visibility "shared or isolated"
    timestamptz archived_at
  }
  GROUP_ACCESS_GRANTS {
    uuid tenant_id FK
    uuid group_id FK
    uuid granted_group_id FK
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
    uuid group_id FK
    uuid id PK
    uuid config_id FK
    uuid config_snapshot_id FK
    text name
    text status
    timestamptz archived_at
  }
  WORKFLOWS {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid agent_id FK
    uuid config_id FK
    uuid config_snapshot_id FK
    text status
    timestamptz archived_at
  }
  TRIGGERS {
    uuid tenant_id FK
    uuid group_id FK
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
    uuid group_id FK "empty = workspace"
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
    uuid group_id FK
    uuid id PK
    uuid connection_id FK
    text external_ref "id at the source"
    text raw "raw content, quarantine only"
    jsonb extracted "typed extract, validated"
    uuid run_id FK "quarantine run"
  }
  RUNS {
    uuid tenant_id FK
    uuid group_id FK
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
    uuid group_id FK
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
    uuid group_id FK
    uuid run_id FK
    numeric max_cost "estimate before call"
    timestamptz created_at
  }
  CHANNELS {
    uuid tenant_id FK
    uuid group_id FK "empty if direct"
    uuid id PK
    text kind "channel, direct"
    text name
    timestamptz archived_at
  }
  CHANNEL_MEMBERS {
    uuid tenant_id FK
    uuid channel_id FK
    uuid group_id FK "member's group"
    uuid account_id FK "one of the two"
    uuid agent_id FK "one of the two"
  }
  MESSAGES {
    uuid tenant_id FK
    uuid group_id FK
    uuid id PK
    uuid channel_id FK
    uuid thread_root_id FK "empty = in the channel"
    uuid actor_account_id FK
    uuid actor_agent_id FK
    text kind "text, approval_request, approval_response"
    text body
    jsonb payload "action, target, fingerprint"
    bool external_origin
    timestamptz created_at
  }
  MENTIONS {
    uuid tenant_id FK
    uuid group_id FK "the message's"
    uuid message_id FK
    uuid agent_id FK
    uuid run_id FK "the created wake-up"
  }
  MEMORIES {
    uuid tenant_id FK
    uuid group_id FK "empty = workspace or personal"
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
    uuid group_id FK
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
    uuid group_id FK "empty = workspace"
    uuid agent_id FK "empty = above"
    uuid workflow_id FK
    text step_key
    text key
    jsonb value
    timestamptz updated_at
  }
  SECRETS {
    uuid tenant_id FK
    uuid group_id FK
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

- validated Every row carries `tenant_id` (the workspace). Content tables also carry `group_id`. RLS filters on both.
- validated When an action is performed, the row always records the workspace **and** the actor, without going through a join. The rest (agent name, mission, etc.) is found via the relation.
- validated The actor is written with two columns, `actor_account_id` and `actor_agent_id`, only one of which is filled (CHECK constraint).
- validated Composite foreign keys `(tenant_id, id)`: the database rejects a row from one workspace pointing to an agent or a group of another workspace.
- validated No deletion: an `archived_at` column (empty while the object is active), to preserve relations.
- validated All technical naming (tables, columns, values) is English, snake_case, tables plural. Displayed texts are English too (the whole codebase is English-only, enforced by the xtask linter).
- validated Archiving exceptions, really deleted: `settings` and `secrets` removed (the log keeps the trace), `budget_reservations` (live table). Everything else is archived.
- validated Group-less rows: the UI sees everything; an agent reads the workspace's and your settings and memory, never the workspace's events.
- validated Starter indexes, to adjust with usage: `(tenant_id, group_id)` everywhere, `messages (channel_id, thread_root_id, created_at)`, active `runs` (partial index on status), full text (GIN) on `memories` and `messages`.
- validated We keep the name `tenant_id` (usual RLS vocabulary); it points to `workspaces.id`. We repeat it on every row, along with `group_id`, because RLS filters row by row without a join. For the rest, we only duplicate when useful.
- validated `uuid` v7 identifiers (sortable by date), and `created_at` on every table, omitted from the diagram.

## Block 1 · Foundation

### accounts

validated

A person. The only table without `tenant_id`, since an account can belong to several workspaces. RLS: you see your own account and those of your workspace members.

| Field | Type | Role |
| --- | --- | --- |
| id | uuid | Primary key |
| email | text | Unique, used to log in |
| name | text | Display name |
| archived_at | timestamptz | Closed account, its traces remain |

### workspaces

validated

The workspace, i.e. the tenant. Its `id` is the `tenant_id` carried by all other rows.

| Field | Type | Role |
| --- | --- | --- |
| id | uuid | Primary key, = tenant_id |
| name | text | Display name |
| archived_at | timestamptz | Closed workspace |

### workspace_members

validated

Account ↔ workspace link table, created as early as the beta to avoid a migration (many-to-many later). The beta remains a single-user tool: a single `owner` row per workspace, no permission management between users.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Primary key with account_id, to workspaces |
| account_id | uuid | To accounts |
| role | text | `owner` only in beta |
| archived_at | timestamptz | Removed member, their actions remain attributed |

### groups

validated

A set of agents that work together (≈ a team). Its `id` is the `group_id` of content rows. Read: own group and the workspace's shared groups. Write: own group only.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | To workspaces |
| id | uuid | Primary key, = group_id |
| name | text | e.g. Dev, Community management |
| visibility | text | `shared` (default) or `isolated`. An allowlist will be added later. |
| archived_at | timestamptz | Archived group |

### group_access_grants

after beta

Allowlist: an isolated group explicitly allows another group to read it.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | To workspaces |
| group_id | uuid | The group that opens |
| granted_group_id | uuid | The group allowed to read |

## Settings and secrets · the cascade

One row = one value set at one level. The more level columns a row fills, the more specific it is. For a step, the engine reads its whole chain (step → workflow → agent → group → workspace) in one query and keeps, for each key, the most specific value.

| Level | Columns filled | `models.default` |
| --- | --- | --- |
| workspace | tenant_id | Sonnet |
| Dev group | + group_id | Opus |
| "summarize" step | + agent_id, workflow_id, step_key | Haiku |

Result: the "summarize" step runs on Haiku, the rest of the Dev group on Opus, everything else on Sonnet.

- validated Settings and secrets in two separate tables, built on the same principle, treated the same at all levels.
- validated An agent NEVER modifies a setting or a secret. The agents' connection is not allowed to write to these tables. Only the UI, used by a person, writes. The builder can only propose.
- validated Explicit level columns (not a generic `target_type` + `target_id`), so the database checks that the target exists and belongs to the same workspace.
- validated Workspace level = a row without `group_id`. No need for a `general` group for that.
- validated The list of possible keys and their format are defined in code (Zod), not in the DB.
- validated No history table: we update the row in place, and the global log records who changed what, the old and the new value. For a secret, the log only notes that it changed, never its value. A removed setting is deleted (nothing points to it), the log keeps the trace.
- after beta Discord-style roles for permissions (what one is allowed to do), for agents then humans: `roles`, `role_permissions`, `role_assignments`.

### settings

validated

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Always filled |
| group_id | uuid | Empty = workspace level |
| agent_id | uuid | Empty = group level or above |
| workflow_id | uuid | Empty = agent level or above |
| step_key | text | Filled = step level |
| key | text | e.g. `models.default`, `models.fallback`, `limits.monthly_budget` |
| value | jsonb | Validated by the key's Zod schema |
| updated_at | timestamptz | Last modification (history is in the log) |

Uniqueness: a single row per level and per key, with `UNIQUE NULLS NOT DISTINCT` (two empty level columns count as equal). Who set it: in the log, not in a column (a single person in beta).

### secrets

validated

Same level columns. The value is encrypted with the master key, stored outside the database. The engine decrypts and injects the secret at call time. The agent never sees it.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id … step_key | uuid | Like `settings` |
| name | text | e.g. `anthropic_api_key` |
| ciphertext | bytea | Encrypted value (with its nonce) |
| key_version | int | Which master key encrypted it, so it can be rotated |
| updated_at | timestamptz | Last modification |

## Block 2 · Agents, workflows, steps

- validated An agent belongs to a single group and is unique. If it is needed in two groups, we duplicate it, or the groups exchange via direct messages, depending on the need.
- validated We distinguish the **config** (the reusable template, in the format of a Claude agent .md, stored in the DB) from the **instance** (the real agent, in a group). A "Dev" agent config can yield 15 agents in 6 groups: 15 separate entities, same starting config. Same principle for workflows.
- validated A workflow (instance) belongs to a single agent; we duplicate it if needed.
- validated **Changed on December 3rd: the database is the source of truth.** Configs keep the standard formats (agents in `.md` with YAML header, workflows in JSON), but they are stored in the `configs` table and edited from the UI. On-demand `.md` / JSON import and export, losing nothing. No more folders or `config_path`.
- validated `configs` holds the working version. When it is applied to an agent or a workflow, the server creates a frozen **snapshot** (`config_snapshots`). An agent stays on its snapshot until one is applied. Every run knows exactly which version ran.
- validated To provide in the UI: "This config has changed. Apply it to this agent?", with a button, agent by agent. It appears when the config's fingerprint no longer matches the agent's snapshot.
- validated Steps live in the workflow's JSON, each with a stable key (`step_key`, e.g. `summarize`). Settings, secrets and runs target this key.
- validated Editing the config changes nothing until applied: the instance runs on its snapshot. On apply, the server validates the JSON, flags removed steps whose settings become orphaned, then creates the new snapshot. The log records who applied it, the old and the new fingerprint. What changed is read by comparing the two snapshots.
- validated Skills: no snapshot or version (Claude Code and others don't version them). The log records each skill read (name + fingerprint) and each edit (`skill_edit`).
- validated Agent drafts: they go through a server tool that creates a `configs` row with `status = draft`. Only you promote it to `active`. No more `drafts/` folder.
- validated Security is enforced by the server, never by the prompt. The prompt is the client, and we don't entrust security to the client.
- validated Event log (for the user, in the DB) separate from technical logs (for us, in files). The log will carry a trace identifier on each event and will be partitioned by month.

### configs

validated

The reusable config (the "Dev" template), which is the source of truth. One config can yield several agents in several groups. Workspace level, without a group. Each modification is recorded in the log (who, old and new fingerprint).

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Its workspace |
| id | uuid | Primary key |
| kind | text | `agent` or `workflow` (comes back: no more path to infer it from) |
| name | text | e.g. "Dev" |
| status | text | `draft` (proposed by an agent) or `active` |
| content | text | The `.md` or JSON, working version, exportable as is |
| content_hash | text | Fingerprint, compared to the instances' snapshot |
| archived_at | timestamptz | Archived config |

### config_snapshots

validated

Frozen copy of a config, taken when it is applied to an agent or a workflow. Never modified. Two instances on the same content share the same snapshot (same fingerprint). The type is read from the config.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id | uuid | Its workspace |
| id | uuid | Primary key |
| config_id | uuid | The original config |
| content_hash | text | Content fingerprint, to detect a change |
| content | text | The content as is, header included |

### agents

validated

The real agent, unique, in a single group. Its settings (model, caps) come from the `settings` cascade.

| Field | Type | Role |
| --- | --- | --- |
| tenant_id, group_id | uuid | Its workspace and its group |
| id | uuid | Primary key |
| config_id | uuid | The config it follows, e.g. "Dev" |
| config_snapshot_id | uuid | The snapshot it applies |
| name | text | e.g. "Project X Dev" |
| status | text | `active`, `paused` |
| archived_at | timestamptz | Archived agent |

### workflows

validated

Same principle as `agents`: a JSON config in the DB as source of truth, an applied snapshot, and the instance attached to a single agent and its group.

## Block 3 · Triggers and runs

Taken from the validated functional architecture (app map, section 8).

- validated `triggers` contains only **configured** triggers: schedule, webhook, connector event. A mention in a message, the end of a child workflow, or a manual retry start a run directly: the run keeps its source (`trigger_id`, `source_message_id` or `parent_run_id`).
- validated **Open connectors.** A connector (Gmail, Google Calendar, LinkedIn, X, an MCP server…) is a code module that declares its *events* (inputs) and its *actions* (outputs). The catalog is in code, not in the DB: adding a connector = zero migrations.
- validated `connections`: a connected account (your Google Calendar), once only, usable as input **and** output. A trigger listens to an event of the connection (`event_key`); an agent calls an action of the same connection as a tool (`action_key`, logged). Nothing is duplicated. Attached to the workspace or to a group, like secrets.
- validated `runs`: one row per wake-up. Child workflows, sub-agents and quarantine are runs attached to the parent, under the same `trace_id`. Empty `workflow_id` = improvised workflow.
- validated Run statuses: `queued`, `running`, `waiting_validation`, `done`, `failed`, `cancelled`. A failure is not a separate status: `failed` + `error_code` (e.g. `provider_down`, `budget_exceeded`), `error_message` (human-readable label) and `resumable` (the UI shows "Retry", resuming at the step).
- validated `run_steps`: each completed step is marked, to resume at the step after a failure. An action carries its state (`pending`, `done`, `unknown`) and its criticality.
- validated **`runs` is a state, not a log.** One row per wake-up, updated as it goes (queued, running, waiting for approval, done…). The engine uses it to resume, pause, and show what is running. It contains no detail: the detail is in the log, whose every event points to its `run_id`. Like a ticket (its current status) and its activity history.
- validated **No separate counter: we sum the log** (like Nod, Romain's idea). Every model call is a log event with its cost. The circuit breaker sums the current month for the relevant key (`connection_id` recorded in `data`) on the partial index of model calls (see block 7), and the monthly partitioning limits reads to the current month. A single source, nothing to keep in sync. We will only add counters (LiteLLM-style) if a measurement shows it is too slow.
- validated **Reservation before the call** (Nod and LiteLLM): `budget_reservations`, a small live table. Before a call, the engine reserves the estimated maximum cost; the circuit breaker counts log + ongoing reservations; the row is deleted as soon as the real cost is in the log. Two parallel runs cannot exceed the cap together.
- review Romain will do a global review of the model once all blocks are in place.
- validated pg-boss keeps its own queue in its schema. `runs` is our business table, readable by the UI and RLS.

## Block 4 · Messaging, published state, group memory

Taken from the validated architecture: Slack-like channels, threads, a mention wakes only the mentioned agent.

- validated `channels`, only two kinds, like Slack and Discord which also store direct messages in their "conversations" / "channels": `channel` = the channel you see (#dev, #general), attached to a group; `direct` = a private conversation between two or more members, with no group of its own. The UI displays them differently.
- validated **No gateway to manage.** An exchange between groups is a direct message between an agent of group A and an agent of group B. The parties are in `channel_members`, each with its group. The server sees that the members come from two groups and applies the strict rules (the recipient accepts the sender, the guardian judges each message). Nothing for you to configure.
- validated `channel_members`: accounts and agents (one of the two per row), with the member's `group_id`. RLS: you see a channel of your group, or a direct conversation in which a member is from your group.
- validated `messages`: human or agent author, `thread_root_id` for threads, `external_origin` label. Messages are content, not the log: the log only notes that a message was posted, with its id.
- validated `mentions`: the text keeps the mention (e.g. `<@id>`, like Slack and Discord), and the server extracts it on write into a separate row. For us a mention wakes an agent: the row links the message to the created run, and is used to filter "my mentions".
- validated `external_items`: raw content received from a connection (mail, page, webhook), readable only by `quarantine` runs. Quarantine writes the typed extract into `extracted` (jsonb, imposed format, validated by the server); only that extract goes to other agents.
- validated `permissions.accepted_senders`: setting (group or agent) listing accepted senders from other groups. Depending on context, you or the guardian approve a new sender.
- later `devices` (account, platform, push token) when we do mobile notifications.
- validated **The guardian judges actions, not messages.** Sending a message (`send_message`) is one action among others (`pay`, `send_email`, `create_ticket`…). The guardian looks at its nature and its target: a message within its group goes through, a message to another group falls under the strict rules, a payment asks for your approval. Its decisions go to the log, attached to the run.
- validated **Memory: `memories` table, one row per note** (Grok Bot style, but on your server; neither a single file like Nod, nor SQLite like OpenBot). Four levels like the cascade: workspace, group, agent, and you (`account_id`: name, timezone, preferences, readable by all your agents).
- validated Metadata inspired by Claude Code (`name`, `description`, type) and Nod (origin, sources, quote, expiration, archive reason). `origin`: `stated` (said by you), `inferred` (deduced by an agent), `external`. A note you edited (`edited_by_human_at`) can no longer be overwritten by an agent.
- validated An agent writes freely at its group level or its own, always via the server tool (controlled group, secrets stripped, logged). At workspace and your levels, it proposes and you approve: no leak from an isolated group.
- validated A screen to view, correct or forget each note, and a `.md` export in Claude format.

## Block 5 · Circuit breakers and approvals

- validated **No approvals table.** A request is a thread message (`kind = approval_request`) with the exact action, its target and a fingerprint in `payload`; the run goes to `waiting_validation`. The response is an `approval_response` message that targets this request. If the action changes, the fingerprint no longer matches and it is rejected. "To process" = requests without a response.
- validated Who can respond is a server rule, not a database constraint: the response carries its author (account or agent). In beta, only a human responds; we can open it to an orchestrator later without a migration.
- validated **Permission rules in `settings`** (key `permissions.rules`, list of action + resource + `allow` / `deny` / `ask`), so with the cascade and without an extra table. Inspired by opencode. An agent can never write them.
- validated **Guardian mode (December 3rd)**: setting `permissions.guard_mode`, set at workspace level and inherited by group then agent via the cascade. `safe`: it always asks. `auto`: the app filters, and "Always allow X" adds X to the allowlist, which is simply an `allow` rule in `permissions.rules` (no extra table). `bypass`: everything goes through, except critical irreversible actions, always forced by the code flags.
- validated No fine-grained tool choice at agent creation in beta: the guardian mode decides.
- validated Approval buttons: **Allow once**, **Always allow**, **Deny**. Only "always" writes a rule (`allow`). The rest goes through the guardian, which denies or asks. If it proves unreliable in practice, we will add `ask` / `deny` (a simple value in the jsonb, no migration).
- validated **Serious cases are forced by code, not by the guardian's judgment.** Each action declared by a connector carries its flags (like MCP tool annotations): irreversible, paid, speaks in your name, outbound. Leaving the group is computed by comparing groups. A third-party tool action without flags is treated as dangerous: always requires approval.
- validated **Circuit breakers without a table.** Caps are settings (delegations, sub-agent depth, replies between agents). The engine checks before each action: spend from the log, counters from `runs` and `messages`. modified 2026-12-03 The budget is a monthly cap **per API key**, optional column `connections.monthly_budget_cap` (empty by default), not a setting: it belongs to the key, not to a group or an agent. Budgets per workflow or per run: after beta. When a circuit breaker trips: run in `failed` + `error_code` (`budget_exceeded`, `too_many_replies`…) + notification.
- validated **Setting families by key prefix**: `models.*` (default, fallback model), `limits.*` (circuit breakers), `permissions.*` (rules), etc. The catalog in code (Zod) gives each key its family, type, default value and merge behavior: most take the most specific value, `permissions.rules` sums the rules of all levels.

## Block 6 · Providers and models

- validated No providers table: a provider is a `connections` row with `kind = model_provider` (Gmail, Calendar… have `kind = app`). The model gateway only reads providers, agent tools only apps.
- validated One connector per way of connecting: API key (`anthropic_api`, `openai_api`, billed per token) or subscription via SDK (`claude_code`, `codex`). With a subscription, the log records tokens and an estimated cost; no cap on the app side, the limit is that of the subscription (`monthly_budget_cap` empty).
- validated Model list and pricing in the provider's code module; model choice via `models.*` settings (default, fallback, cascading).
- at implementation Read each subscription's terms of use, provider by provider. Hook the guardian into the SDK hook points (Claude Agent SDK: `canUseTool`, hooks, allowed tools; Codex to check).

## Block 7 · Global log

- validated `events` table, append-only, no secrets: `tenant_id` (the workspace), `group_id`, actor (`actor_account_id` or `actor_agent_id`), `trace_id`, `run_id`, `category`, `type`, `data` (jsonb), `created_at`.
- validated Native Postgres partitioning by month on `created_at` (no extra column, transparent to the code). A query for the month only reads that month; archiving an old month = detaching its partition.
- validated `category` + `type` without repetition (`model` + `call`). The `model.call` format exists only in the API and code.
- validated Tokens, cost and model stay in `data`. Partial index (group, date) limited to `category = model` for the circuit breakers. If it ever gets slow: generated column from the jsonb, or a dedicated table filled from the log, losing nothing.

## Global review

Romain's answers from December 1st, reported on each row. Review closed on December 1st; next step after a few weeks of use: log analysis.

### Inconsistencies to fix on the page

| No. | Finding | Proposal |
| --- | --- | --- |
| R1 | Block 3's intro says "everything is proposed", while most points are validated. | Fix the text. applied |
| R2 | The "No separate counter" point talks about an index that contains the cost, while block 7 keeps the cost in `data` with a partial index. | Align with block 7. applied |
| R3 | The example setting keys (`default_model`, `monthly_budget`) don't follow the validated prefixes (`models.default`, `limits.monthly_budget`). | Rename the examples. applied |
| R4 | Block 2 still talks about "transmission" between groups, dropped in favor of direct messages. | Replace with "direct messages". applied |

### Gaps: what is missing from the model

| No. | Finding | Proposal |
| --- | --- | --- |
| R5 | The list of accepted senders ("the recipient accepts the sender" between groups) is stored nowhere. | Proposed: a `permissions.accepted_senders` setting at group or agent level, no table. applied |
| R6 | Raw external content (mail, page, webhook), readable only by quarantine, and the typed extract it produces are not modeled. | Proposed: an `external_items` table (raw, source, connection) readable only by `quarantine` runs; the typed extract in a jsonb column of the same row, validated by the server. applied |
| R7 | The push notification tokens of your devices (mobile) are stored nowhere. | Proposed: a small `devices` table (account, platform, push token). noted, later |
| R8 | Workflow drafts created by an agent (validated in the architecture): config folders are out of agents' reach, so where does the draft go? | Proposed: the agent goes through a server tool that writes into a `drafts/` folder; only you promote it to a real file. Since December 3rd: a config in `draft`. applied (local disk in beta) |
| R9 | Which version of a skill ran? Agents and workflows have their snapshot, not the skills read during a run. | Record the fingerprint of each skill read in the log, and `skill_edit`; `skill` removed from snapshots. applied |

### Technical rules to pin down

| No. | Finding | Proposal |
| --- | --- | --- |
| R10 | Settings uniqueness: with empty level columns, Postgres treats two NULLs as different, and would let duplicates through. | Use `UNIQUE NULLS NOT DISTINCT` (Postgres 15+). applied |
| R11 | Group-less rows (workspace events, connections, global settings, personal memory): who can read them? | Proposed: the UI (you) sees everything; an agent reads the workspace's and your settings and memory, but not the workspace's events. applied |
| R12 | `mentions` has no `group_id`, unlike the convention. | Add `group_id` (the message's). applied |
| R13 | `run_steps` has neither a primary key nor dates. | Add `id`, `started_at`, `ended_at`. applied |
| R14 | Exceptions to "we archive, we don't delete": `settings`, `secrets` (removed), `budget_reservations` (live). | List them in black and white; everything else is archived. applied |
| R18 | Diagram: under `messages`, two relations seemed to go nowhere (reported by Romain). The "thread" loop links a message to its root message, in the same table. The links to the author (account or agent) and to the mentioned agent were missing. | Fixed: author and mentioned-agent links added. To re-check. applied |
| R15 | Base indexes: `(tenant_id, group_id)` everywhere, `messages (channel_id, thread_root_id, created_at)`, active `runs` (partial index on status), full-text search (GIN) on `memories` and `messages`. | Validate the list. applied, to adjust with usage |

### Duplicates spotted

| No. | Finding | Proposal |
| --- | --- | --- |
| D1 | `settings` and `secrets` kept `actor_account_id`, already in the log at each modification. | Removed. applied |
| D2 | `config_snapshots.kind` repeated what the file path says. | Removed. Since December 3rd, `kind` lives on `configs` (no more path). applied |
| D3 | `tenant_id` / `group_id` repeated everywhere, `channel_members.group_id`, `group_access_grants.tenant_id`. | Kept on purpose: RLS filters each row without a join. validated |

### Points left "proposed", to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R16 | Actor in two columns (`actor_account_id` / `actor_agent_id`, only one filled); composite foreign keys `(tenant_id, id)`; uuid v7 identifiers and `created_at` everywhere; key catalog in Zod; applying a workflow JSON (validation, orphaned settings flagged); `runs` and `run_steps`; pg-boss in its own schema. | Validate as a block or in part. validated |

### Pushed after beta, to confirm

| No. | Finding | Proposal |
| --- | --- | --- |
| R17 | Allowlist between groups (`group_access_grants`), roles and permissions between humans, published state, `ask`/`deny` rules, multiple users per workspace, LiteLLM-style spend counters, semantic search (pgvector). | Confirm that none of this is missing from the beta. validated |
