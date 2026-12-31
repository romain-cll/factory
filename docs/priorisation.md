# Prioritization — what we build, in what order

Design source of truth: [data-model.md](./data-model.md) (full data model, per-table statuses).

## Prioritization rules (locked)

1. **We only create a table when its content is ~90% stable.** Migrations are additive; what locks us in is renames and FKs placed early toward fuzzy concepts. We create the stable, we defer the fuzzy.
2. **The data model is the map of everything**: no table exists outside the data model without being documented there first. Each table has a status (`done` / `beta` / `after beta` / `later`).
3. **We serve the goal, not the data model**: milestone 1 = a logged model call with its cost; milestone 2 = an agent that runs on its own.

## Adopted order (V1, locked on 2026-12-06)

| Order | Block | Tables | Status |
|---|---|---|---|
| 1 | Core identity + auth | `accounts`, `auth_codes`, `sessions`, `devices`, `licenses` + Resend OTP login | ✅ done (migration `0001_core_init.sql`) |
| 2 | Business foundation | `workspaces`, `workspace_members` | ✅ done (`1001_metier_v2.sql`) — `groups` removed by the Dec 7th redesign (migration `1006`): a category is a `channels` row with `kind = 'category'` |
| 3 | Global event log | `events` (partitioned by month, `category`/`type`/`data`) | ✅ done (`1001_metier_v2.sql`) |
| 4 | Settings cascade | `settings` | ✅ done (`1001_metier_v2.sql`; catalogue, cascade levels, seeded defaults: migration `1018` + registry + endpoints, 2026-12-27) |
| 5 | Encrypted secrets | `secrets` (`ciphertext`, `key_version`) | ✅ done (`1001_metier_v2.sql`) |
| 6 | Agents (simple version) | `agents` without `config_id`/`config_snapshot_id` | ✅ done (`1001_metier_v2.sql`) — **last because it depends on provider keys** |

✅ Done (2026-12-06): `POST`/`GET /api/v1/secrets` endpoints — AES-256-GCM encryption, master key read from `FACTORY_SECRETS_MASTER_KEY` (outside the DB, outside the repo), value never returned nor logged. Migration `1002`: `secrets` level columns made nullable (workspace level = row without `group_id`, see data model).

✅ Done (2026-12-06): GPUI client — OTP login (email → code → session persisted in `~/.factory/session.json`), "secrets" screen to save a provider key (e.g. `mistral_api_key`) via `POST /api/v1/secrets`, masked list. Note: with `RESEND_API_KEY` set, the OTP goes out by email (Resend account); without it, it is logged by the API (dev mode).

✅ Done (2026-12-06): UI migration to **gpui-kit 0.12.0** (exact pin) + design system `crates/app-design` (the only crate allowed to import gpui-kit, xtask lint `ui_isolation`: rules R1/R4/R5 in `docs/ui.md`). Login + secrets screen migrated, native text field (`AppInput`), dark theme via semantic tokens. Vendored reference: `docs/reference/gpui-kit` (submodule).

✅ Done (2026-12-11): desktop migrated from GPUI to **Electron** (`apps/desktop`, electron-vite + React + TanStack + shadcn preset `bJysdLb3g` + typed i18next + ts-rs bindings from `crates/shared`). `crates/desktop` and `crates/app-design` removed; UI string/error rules moved to ESLint (`local/ui-strings`, `local/english-only`, `local/no-comments`). Rules: `docs/ui.md`.

✅ Done (2026-12-06): **milestone 1** — first logged model call: `POST /api/v1/model/call`. The server decrypts the provider secret at call time (the client never sees it) and logs the call in `events` (category `model`, type `call`) with usage, estimated cost and latency. Desktop "model" screen with provider picker.

✅ Done (2026-12-06): **milestone 2** — an agent that runs on its own. Since the December 14th redesign it is a **session**, not a run: a mention in a thread opens the session of that agent there (`agent_sessions`, migration `1012`), the engine executes it against the model, logs `session` + `model` + `tool` events with `session_id`/`trace_id`/`actor_agent_id`, and the answer is published back in the thread. `runs` and `run_steps` are gone: a session is the unit of execution, one execution at a time.

## Current block (started 2026-12-08): messaging — Slack-like channels to talk to agents

Block 4 of the data model, already `validated` there. Done so far:

- ✅ Dec 7th redesign applied: `groups` removed, categories are `channels` rows (`kind = 'category'`), agents at workspace level, `channel_id` on content tables (migrations 1005–1007)
- ✅ `channels`/`channel_members`/`messages`/`mentions` tables + REST endpoints (list/create channels, list/post messages)
- ✅ WebSocket `/api/v1/ws?token=…`: one broadcast room per channel, `subscribe`/`unsubscribe` commands, `message_created`, `session_updated` and `session_delta` events; mention `<@agent_id>` queues the message in the session of that agent in the thread and wakes it
- ✅ Desktop "Channels" screen: channel list, live message thread (WS), composer
- ✅ Threads: the channel lists root messages with their reply count, `GET /api/v1/threads/{id}` returns a thread and its replies, and the desktop opens it in a panel beside the channel - the same components on both sides. **An agent always answers inside a thread**: the thread of the message that woke it, or that message itself when it was posted at channel level; it will only write at channel level the day it opens a thread on its own
- ✅ Provider streaming: `ModelProvider::chat_stream` (a stream that owns its client and key, with a non-streaming fallback), Mistral SSE behind it, coalesced `session_delta` frames in the channel room, ephemeral desktop bubble replaced by the posted message; the log gains `first_token_ms` and `streamed`

- ✅ Sessions (December 14th redesign, migration `1012`): one session per `(thread, agent)`, a provider-neutral `transcript` (append-only jsonb, projected per provider at call time) and a `pending_inputs` queue drained at the tool boundary, so a burst of inputs costs one turn. Statuses `running`, `waiting_user`, `done`, `failed`, `cancelled` (a session is never queued: what waits for its turn is an input, in `pending_inputs`); an immediate stop writes `cancelled` and cuts the open provider stream. `GET /api/v1/sessions?thread_root_id=…`, `GET /api/v1/sessions/{id}`, `POST …/inputs` (a note written in the session), `DELETE …/inputs/{input_id}` (take it back before it is read), `POST …/answers` (the answer to a `waiting_user` question), `POST …/stop`
- ✅ Tools: a registry in `crates/api/src/tools` (name, description, argument schema, `server`/`client` location, risk flags), the `tool_isolation` lint rule, `read_thread` (scope forced to the session's own thread) and `ask_question` (a client tool: the session stops and waits for a person). Every call is logged as `tool/call` and `tool/result`, never with its arguments nor its content
- ✅ Desktop: the thread lists the sessions of its agents with their status, one opens in a third column (`?session=<id>`) with the transcript, the calls of a turn grouped in one accordion, the question card and the queue above a composer that is never disabled
- ✅ December 17th: `publish` is the tool that writes in the thread, with **no character limit** and **one message per execution** (a second call gets an error result); the final text of a turn is never published automatically, and an execution that published nothing gets one reminder turn. A question is a single `question` message rendered as a card only, which keeps its answer in `payload.answer` (`message_updated` event, migration `1015`). A person is named `<@uuid>` in everything a provider reads, never by name or email (`read_thread`, destination line; `accounts.name` is the username at signup, migration `1016`), and the desktop resolves that mention through `GET /api/v1/members`. The instructions of a session are frozen at birth in `agent_sessions.system_prompt` (migration `1017`): identity `You are the agent <@uuid>, named "…"`, mission and rules, never rewritten, fingerprinted in `session.started`; the destination line stays dynamic context so an automatic wake can still acquire its thread
- ✅ December 27th: one shared posting path (`crates/api/src/messages.rs`) serves the human `post_message` endpoint and the `publish` tool alike, so mention parsing and wake work by construction for agents; a mention wakes only an **effective member** of the channel (direct `channel_members` row, or the parent category's row when the channel is public — one predicate in `crates/api/src/membership.rs`, human posts included), and at most **three** agent mentions per message wake (the `limits.max_agent_mentions` setting since 2026-12-28, seeded default 3). The read tools `list_channels`, `list_threads`, `list_members` (mention ids only, never names or emails) are scoped by the same predicate, `GET /api/v1/tools` exposes the registry as OpenAPI components, and the `tool_isolation` lint derives the forbidden tool names from the registry modules instead of a hardcoded list

✅ Done (2026-12-27): the **settings catalogue** — key registry in `crates/shared` (`SettingKey`/`SettingSpec`/`CATALOG`), migration `1018` (cascade level columns on `settings` and `secrets`, CHECKs, composite FKs, widened unique indexes, seeded-default backfill), seeding at workspace creation, cascade resolution (most specific wins, model family as a coherent pair walking step → workflow → executing agent), and the `/api/v1/settings` endpoints (catalog, rows with orphans flagged, resolved, PUT, DELETE with reset-to-default semantics). Out of scope: `memories`, approvals/guardian decisions.

✅ Done (2026-12-28): the **first consumers plugged** — new catalogue key `limits.max_agent_mentions` (integer 1…100, seeded default 3, migration `1019` backfills existing workspaces idempotently); `limits.tool_output_chars` replaces the `OUTPUT_CHARS` constant (the engine resolves it once per execution over the session's chain into `ToolContext.tool_output_chars`, every tool truncates with the context value); `limits.max_agent_mentions` replaces the `MAX_AGENT_MENTIONS` constant (the shared posting path resolves it at mention-parse time over the message's channel chain — channel → category → workspace). Both consumers keep a defensive fallback to the historical cap for hand-edited databases. The model keys stay cataloged but **unplugged** (the engine keeps reading `agents.model`); level-aware secrets endpoints and the desktop settings screen remain out of scope.

✅ Done (2026-12-31): the **model-key plugging** (docs/design-model-plugging.md) — the engine resolves `agent.model` + `agent.key` (+ optional `agent.model.fallback`) once per execution over the session's chain via `shared::cascade::resolve_model`, instead of the `agents.model` column and an arbitrary most-recently-updated key; an unset pair fails with the new stable code `model.unset`; a `provider.call_failed` before any token retries once with the fallback model (mid-stream failures never retry); migration `1021` backfilled the columns into agent-level settings rows (key = the workspace's most recently updated secret, mimicking the old behavior) and dropped them; the desktop Agents dialog assigns key → model → fallback through `PUT /api/v1/settings` at the agent level. Decisions locked with Romain: agent level only, explicit error on unset, fallback wired now.

## Chantier (announced 2026-12-30, completed 2026-12-31): durable execution architecture

✅ Done (2026-12-31): all 7 roadmap steps shipped (announcement PR #53, steps 1–6 as PRs #54–#61, step 7 = the docs PR carrying the runbook) — see [architecture-execution.md](./architecture-execution.md): pgmq durable queue in its own schema, api/worker roles in one binary, execution leases with owner-fenced finish, replay on infra interruption only with a per-execution poison pill (`session.replay_exhausted`), transcript publish marker, stop & WS fan-out via LISTEN/NOTIFY. Data-model impacts documented in [data-model.md](./data-model.md) (R16 revised, `agent_sessions` lease columns, fencing revision, replay semantics, `marker` transcript entry). Operations — pgmq installation, backups, tuning constants, known limitations: [self-hosting.md](./self-hosting.md).

## Explicitly deferred (statuses in the data model)

- `workflows`, `configs`/`config_snapshots` (builder), `triggers`, `connections`, `external_items`, `budget_reservations`, `memories`, `group_access_grants`
- Reason: these blocks are likely to evolve; we will create them when their content is stable, via additive migrations.
