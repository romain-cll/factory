# Design proposal · Settings catalogue + cascading settings

Status: **proposal, revision 7 — FULLY VALIDATED by Romain** (all decisions incorporated:
Decision 1 key naming, Decision 2 seeded defaults, P1 per-level model keys with dynamic
inheritance from the executing agent, P2 reset-in-transaction, P3 backfill in migration
1018, P4 limits.* names unchanged, Q1–Q7). One sub-decision is deliberately deferred to
the future model-plugging chantier (the `agents.model` columns' fate) — see section 12** —
no code written, nothing committed.
Date: 2026-12-18 (rev 1), revised 2026-12-18 (rev 2–7). Author: design session
(brainstorming phase).

Revision 8 (implementation record, 2026-12-28, follow-up PR): the catalogue of
revision 7 is implemented (PR #50) and the **first consumers are plugged** —
section 9 item 1 (`limits.tool_output_chars` → `ToolContext.tool_output_chars`,
the `OUTPUT_CHARS` constant is gone) exactly as written here, plus one addition
the proposal did not list: a new catalogue key `limits.max_agent_mentions`
(integer 1…100, seeded default 3, full chain, migration `1019` backfills
existing workspaces idempotently) plugged into the shared posting path
(`crates/api/src/messages.rs`) at mention-parse time. **Deviation, minimal
choice recorded**: section 9 named only the tools cap as first consumer, so the
mention cap's resolution chain — the message's channel chain (channel →
category → workspace), no agent rung for a per-message cap, defensive fallback
to the validated 3 for hand-edited databases — was chosen at implementation
time and is flagged for Romain's review. The model keys stay cataloged but
unplugged ("do not plug model.default" stands).

Revision 9 (2026-12-31, model-key plugging, see [design-model-plugging.md](./design-model-plugging.md)):
the model family is now consumed by the engine. Two validated points of this document are
revised there with Romain's approval: **Q3** ("`Unset` → provider default at call time")
becomes an explicit `model.unset` error for the model family, and **section 12's deferred
sub-decision** (the fate of the `agents.model` / `agents.fallback_model` columns) is resolved:
migration `1021` backfilled them into agent-level settings rows and dropped the columns.

Sources of truth recalled here: `docs/data-model.md` (section "Settings and secrets · the
cascade", block 5, review rows R10/R14/R16/D1/D3) and `docs/priorisation.md` ("Next in this
block: the settings catalogue"). Everything below stays inside the validated decisions;
points that need a new decision are listed as open questions at the end.

## 1. What exists today (explored, not assumed)

- The `settings` table exists (migration `1001_metier_v2.sql`, altered by `1007`): columns
  `tenant_id, agent_id, workflow_id, step_key, key, value jsonb, updated_at`. Unique index
  `idx_settings_unique ON settings (tenant_id, key) NULLS NOT DISTINCT` (R10).
- **There is no `channel_id` column on `settings` yet** (nor on `secrets`). Migration `1007`
  says so in its own header: *"the channel_id column is added with the cascade UI, the
  indexes will widen then (additive)"*. Consequence: **one additive migration is required**
  (section 8), covering both tables per Q1 — the brief's "expected: none" does not hold
  against the code.
- No Rust code reads or writes `settings`. No handler, no route.
- `crates/shared/src/cascade.rs` already exists: a pure, unit-tested `resolve()` (most
  specific wins over a list of levels). It is the natural home for the resolution rule.
- `crates/api/src/tools/mod.rs:23` holds `pub const OUTPUT_CHARS: usize = 20_000`, documented
  as *"the `limits.tool_output_chars` setting of the day the settings catalogue exists"*.
  Consumed by `tools/read_thread.rs:127` via `shared::tool::truncate_middle`.
- Model choice today: `sessions/execute.rs` reads the `agents.model` / `agents.fallback_model`
  **columns** (simple version from `1001`) and passes `Turn { model: agent.model.clone() }`;
  `models/mod.rs::resolve_key` falls back to `provider.models()[0]` when `None` and rejects a
  model outside the provider's catalog. `CreateAgent`/`UpdateAgent` expose those columns to
  the desktop.
- **Provider API keys already live in the `secrets` table, encrypted** (AES-256-GCM,
  `ciphertext` + `key_version`, master key outside the DB — migration `1001`, altered since).
  The gateway references a key **by the id of its `secrets` row**, which carries the
  `provider`, decrypted at call time, never client-side (`crates/api/src/models/mod.rs`:
  `Gateway::chat_for_key` / `stream_for_key(pool, master_key, tenant_id, key_id, turn)` read
  the row by id). The model call handler logs `secret_id` in the `events` row
  (`handlers/model.rs`). The session engine currently picks the key with
  `load_key(state, tenant_id)` (`sessions/execute.rs:493`): the most recently updated
  `secrets` row of the tenant, 422 "no provider key in this workspace" when none. This
  existing path is what a cascade `*.key` reference would feed (section 5) — Romain's
  intuition verified against the code.
- Closest existing pattern: `crates/api/src/handlers/secrets.rs` — utoipa annotations,
  `validator` on the payload, typed `AppError::coded(ErrorCode::…, status, detail)` errors in
  the `{"error": {"code", "detail"}}` wire format, `resolve_tenant` for the workspace, upsert
  via `ON CONFLICT`, extra catalog check against the gateway (`state.gateway.provider(…)`).
- Events: handlers insert into `events` inline (`handlers/channels.rs:286`,
  `handlers/model.rs:52`); `sessions/wake.rs::log_event` is session-scoped (agent actor).
- Tests: pure unit tests in `shared`/`api`; DB integration tests exist
  (`sessions/tests.rs`) but are **skipped unless `FACTORY_TEST_DATABASE_URL` is set** (CI runs
  nextest with no Postgres). Offline compilation via `.sqlx/` (`SQLX_OFFLINE=true`).
- xtask linters that will apply to the new code: `english_only`, `no_comments`,
  `module_isolation`, `provider_isolation`, `tool_isolation`. Hard rules: no `//` comments
  (`///` docs expected), no `unwrap` outside tests, typed errors, serde + validator on all
  incoming data.

## 2. Validated decisions this design implements (no re-litigation)

- One row = one value at one level; explicit level columns, never a generic
  `target_type`/`target_id`.
- A row targets **either** a category/channel (`channel_id`) **or** an agent and below
  (`agent_id`, `workflow_id`, `step_key`), never both (CHECK).
- For a session, **the origin channel counts before the category, and the agent before the
  channel** (Dec 7th). Chain, from most general to most specific:
  `workspace → category → origin channel → agent → workflow → step`.
- The list of possible keys and their format is defined **in code**, not in the database
  (the data model says "Zod"; the Rust equivalent in this repo is serde + `validator`).
- No history table: the row is modified in place, the global `events` log records who
  changed what with the old and the new value. A removed setting is **deleted** (R14).
- Setting families by key prefix (data model): `models.*`, `limits.*`, `permissions.*` —
  **amended by Decision 1** (Romain, 2026-12-18): keys are named after the entity that owns
  the setting, so the model keys become `agent.model` / `agent.model.fallback` (family
  `agent.*`) instead of `models.default` / `models.fallback`. `docs/data-model.md` must be
  amended at implementation time (it still shows `models.*`). Most keys take the most
  specific value; `permissions.rules` will sum across levels (merge behavior lives in the
  registry, not in the resolution code).
- **Decision 2** (Romain, 2026-12-18): defaults are **seeded rows** in the `settings` table,
  written at workspace creation — the catalogue is the **write-time** reference only, never
  consulted at read time. See sections 3, 5, 6, 8.
- **P1 (answered)** (Romain, 2026-12-18, translated from dictation): "each level that uses
  *.model must also have a *.provider or *.key pointing to the uuid of the key stored in the
  database, but we do not put the keys directly in the settings. They stay in their secure
  store" — every level that uses a `*.model` setting also carries a `*.key` setting
  whose value is the **UUID of a `secrets` row**: a reference, never the secret (secrets
  stay encrypted in their own store). Verified against the code (section 1): this feeds the
  existing call-time path. **Naming confirmed (option B)**: per-level keys `agent.model` /
  `agent.key` / `workflow.model` / `workflow.key` / `step.model` / `step.key` (+ `.fallback`);
  **no `*.provider` key** ("the key is already associated with a provider, no need for this
  reference"); `*.key` **required at the same level** whenever `*.model` is set; resolution
  inherits **dynamically from the executing agent** (section 5). Several `secrets` rows per
  provider are possible — the `*.key` reference selects which one.
- An agent never writes settings; only the UI used by a person writes (enforced by the DB
  role, and by these endpoints being behind `require_auth` with an account actor).
- Exception to "no re-litigation": **Q2** (`limits.monthly_budget`) deliberately tensions
  with the validated Dec 3rd budget decision — see section 4. The tension is flagged, not
  silently overridden: `docs/data-model.md` must be amended when implementation starts.

## 3. The key registry · `crates/shared/src/settings.rs` (new module)

The registry is the single source of truth for keys, in `shared`. Per **Decision 2** it is
the **write-time reference** (key exists, value shape valid, level allowed) and the
**seeding source at workspace creation** — it is never consulted at resolution time.

```rust
/// A setting key of the catalogue. The serde rename is the exact wire name,
/// exported to TS and OpenAPI from the same source (same pattern as ErrorCode).
/// Model key names confirmed (P1 answered, option B): one key per level, named
/// after the owning entity (Decision 1), plus the secrets-row reference. No
/// *.provider key — the provider is carried by the referenced secrets row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub enum SettingKey {
    #[serde(rename = "agent.model")]
    AgentModel,
    #[serde(rename = "agent.key")]
    AgentKey,
    #[serde(rename = "agent.model.fallback")]
    AgentModelFallback,
    // workflow.model / workflow.key / step.model / step.key (+ .fallback):
    // naming confirmed (P1), variants join with the workflows block.
    #[serde(rename = "limits.tool_output_chars")]
    LimitsToolOutputChars,
    #[serde(rename = "limits.monthly_budget")]
    LimitsMonthlyBudget,
}

/// Where a key may be set. Ordered from most general to most specific.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingLevel {
    Workspace,
    Category,
    Channel,
    Agent,
    Workflow,
    Step,
}

/// What a setting value references, if anything. Drives API-side validation
/// beyond the pure shape check (existence + same tenant), which needs the DB.
pub enum ReferenceKind {
    /// The value is the UUID of a `secrets` row — a reference, never the secret.
    SecretRow,
}

/// How the cascade combines the levels of one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeBehavior {
    /// The most specific level wins (the default for every key today).
    MostSpecific,
    /// The values of all levels are summed (reserved for `permissions.rules`).
    Sum,
}

/// The static definition of one key.
pub struct SettingSpec {
    pub key: SettingKey,
    /// One line of English, shown by the catalog endpoint and the desktop form.
    pub description: &'static str,
    /// Levels where this key may be written (write-time rule, enforced on PUT).
    pub levels: &'static [SettingLevel],
    /// The value SEEDED as a workspace-level row when a workspace is created
    /// (Decision 2). `None` = no row is seeded; the key can then resolve to
    /// `Unset` and the consumer applies its own fallback. Never read at
    /// resolution time: defaults live in the settings table as rows.
    pub default: Option<serde_json::Value>,
    /// Set for reference keys (`*.key`): the API validates that the referenced
    /// row exists and belongs to the same tenant.
    pub references: Option<ReferenceKind>,
    pub merge: MergeBehavior,
}

/// The whole catalogue, in declaration order.
pub const CATALOG: &[SettingSpec] = &[…];

impl SettingKey {
    /// The spec of this key (panics nowhere: every variant has a spec, tested).
    #[must_use]
    pub fn spec(self) -> &'static SettingSpec { … }
    /// Parses a wire name (`"agent.model"`); `None` = unknown key.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> { … }
    /// Validates a jsonb value against this key's format (shape only — reference
    /// existence is checked in the API, which has the database). The error string
    /// is the clean English `detail` of the 422 (never a Rust debug dump).
    pub fn validate_value(self, value: &serde_json::Value) -> Result<(), String> { … }
}
```

Validation per key is a small typed deserialize + `validator` derive, e.g.
`limits.tool_output_chars` deserializes into `{ "value": u32 }` with
`#[validate(range(min = 1, max = 200_000))]`; `agent.model` into a non-empty string
(`length(min = 1, max = 100)`); `agent.key` into a UUID; `limits.monthly_budget` into a
non-negative number. Shape rules live in `shared` and are enforced at write time.
**Reference validation** (`*.key`: the `secrets` row exists and belongs to the same tenant)
happens in the API handler, which has the database — driven by `spec.references`.
**Model-vs-provider consistency** is also checked at write time now (P1 answered): the
referenced `secrets` row carries its `provider`, so the model id can be validated against
that provider's catalog on PUT — this supersedes Q3's call-time-only validation for model
keys; the existing call-time check in `resolve_key` remains as a safety net.

Why an enum + const catalog rather than a `HashMap` built at runtime: adding a key is a
compile-time-changing, reviewable diff; `from_name` and `spec` are total functions whose
completeness is asserted by a unit test (every variant has exactly one spec, wire names are
unique, every declared default validates against its own schema, keys without a default are
asserted `None`, reference kinds are asserted on the `*.key` specs).

## 4. Initial catalogue

| Key | Value format | Seeded default (Decision 2) | Levels | Consumer |
| --- | --- | --- | --- | --- |
| `agent.model` | string (model id) | **none** — no row seeded | agent only (confirmed, P1) | not plugged yet ("do not plug model.default") |
| `agent.key` | **UUID of a `secrets` row** — a reference, never the secret; selects which key when several rows share a provider | none — no row seeded | agent only (confirmed, P1) | not plugged yet |
| `agent.model.fallback` | string (model id) | none — no row seeded | agent only (confirmed, P1) | later, with the fallback path |
| `limits.tool_output_chars` | integer 1…200 000 | `20000`, seeded at workspace creation | **workspace → step, full chain (confirmed)** | every tool, via `ToolContext` — **plugged (rev 8)** |
| `limits.max_agent_mentions` | integer 1…100 | `3`, seeded at workspace creation, backfilled by migration `1019` (rev 8) | **workspace → step, full chain** (added rev 8, like the other `limits.*` keys) | the shared posting path's mention cap — **plugged (rev 8)** |
| `limits.monthly_budget` | number ≥ 0 (euros / month) | none → no cap, no row seeded | **workspace → step, full chain (confirmed)** | circuit breaker, when built |

`workflow.model` / `workflow.key` / `step.model` / `step.key` (+ `.fallback` variants):
naming confirmed (P1, option B); the variants join with the workflows block — the level
columns already exist in the schema.

**Decision 1 — naming logic (Romain, translated from dictation):** "we must proceed by
logic. A model has no agent and no fallback. However an agent uses a model, and a fallback,
so model.agent or model.fallback does not exist. Conversely agent.model and
agent.model.fallback do". Keys are named after the entity that **owns/uses** the setting.
Combined with his earlier clarification ("step.model > workflow.model > agent.model, no
model for a channel or a workspace"), the model setting exists **only at agent/workflow/step levels,
most specific wins, never at workspace/category/channel**. **Data-model amendment flagged:**
the validated data model still shows `models.default` / `models.fallback` and the `models.*`
family; Decision 1 renames them, and `docs/data-model.md` must be amended at implementation
time.

**P1 — key references, never secrets (Romain, translated from dictation):** "each level that
uses *.model must also have a *.provider or *.key pointing to the uuid of the key stored in
the database, but we do not put the keys directly in the settings. They stay in their secure
store". Verified against the code (section 1): the `secrets` table already
stores provider API keys encrypted, the gateway already references a key by its `secrets`
row id and decrypts at call time, and the model handler already logs `secret_id`. So each
level that uses `*.model` also carries a `*.key` setting whose value is the **UUID of a
`secrets` row**. **Answered refinements**: no `*.provider` key ("the key is already
associated with a provider, no need for this reference" — the provider rides on the
referenced row);
`*.key` is **required at the same level** whenever `*.model` is set (validated); several
`secrets` rows per provider are possible and the `*.key` reference **selects which one**.
Write-time rules (validated):

- `L.key` PUT: the value must be a UUID; the referenced `secrets` row must **exist** and
  **belong to the same tenant** (else 422). Any same-tenant row is acceptable — including a
  second row for the same provider.
- `L.model` PUT: a `L.key` row must exist **at the same level** (validated), and the model
  id must belong to the **provider carried by that referenced row** (gateway catalog check
  at write time — the provider is known via the reference).
- The settings row holds only the UUID; the ciphertext never enters `settings`; the
  `events` log records the reference id (already the `secret_id` pattern), never a secret.

**Decision 2 — defaults are seeded, not read (Romain, translated from dictation):** "the
default must be seeded at workspace creation, we must not look it up in the catalogue every
time. The catalogue is just the reference for writing settings, not for reading."
Mechanics in section 5 (seeding, backfill) and section 6 (endpoints).
Consequence kept from Q3: `agent.model` seeds **no** row (a new workspace has no provider
key configured, so no model can be assumed); when no row exists anywhere it resolves to
`Unset` and the consumer applies its own fallback (provider default at call time).
`limits.tool_output_chars` seeds `20000`.

**Q2 tension, flagged not overridden.** Romain decided to **include**
`limits.monthly_budget` in the initial catalogue, while the validated Dec 3rd decision
(data model, block 5) puts the monthly budget on `connections.monthly_budget_cap` — per API
key, and `connections` is deferred. Both can coexist because they cap different axes:

- `connections.monthly_budget_cap` (decided Dec 3rd): a cap **per provider API key**,
  carried by the key's own row.
- `limits.monthly_budget` (this catalogue): a cap **per workspace / category / channel /
  agent / workflow / step** (full chain, confirmed), across all keys, enforced by the
  circuit breaker from the `events` log.

Proposed reconciliation, to write into `docs/data-model.md` when implementation starts
(the data model is the map; a validated decision changes there first, never only in code):
amend the Dec 3rd bullet to state that the per-key cap on `connections` and the cascading
`limits.monthly_budget` setting are two complementary circuit breakers, and the engine
enforces both (a call is refused when either cap is reached). If Romain prefers a single
mechanism instead, the alternative is to drop the key from the catalogue and keep only
`connections.monthly_budget_cap` — his call; the override of a validated decision stays
explicit here either way.

Deliberately **not** in the first cut:

- `permissions.guard_mode` / `permissions.rules` — validated in the data model (block 5) but
  the guardian is not built; they join the catalog with the guardian chantier. The registry
  shape already carries what they need (`levels`, `MergeBehavior::Sum`).
- Per-tool caps — the data model says "one global setting caps every tool, per-tool overrides
  later".
- `workflow.*` / `step.*` model keys — naming confirmed (P1); they join with the workflows
  block; the level columns already exist in the schema.
- Fallback across providers (a fallback model on another provider would need its own key
  reference) — later, with the fallback path.

## 5. Cascade resolution · one query, values only from rows (Decision 2)

**Chain for a session** (session in channel `C` under category `K`, agent `A`, workflow `W`,
step `S`; any element except the agent may be absent — direct channel has no category, an
automatic wake has no channel yet):

| Rank | Level | Row matches |
| --- | --- | --- |
| 0 | workspace | all level columns NULL |
| 1 | category | `channel_id = K`, `agent_id` NULL |
| 2 | origin channel | `channel_id = C`, `agent_id` NULL |
| 3 | agent | `agent_id = A`, `workflow_id` NULL, `step_key` NULL |
| 4 | workflow | `agent_id = A`, `workflow_id = W`, `step_key` NULL |
| 5 | step | `agent_id = A`, `workflow_id = W`, `step_key = S` |

**One query** fetches every candidate row of the chain (all keys; resolution filters by key
in Rust, so the ordering rule has a single source of truth and is unit-testable without a
database):

```sql
SELECT key, value, channel_id, agent_id, workflow_id, step_key, updated_at
FROM settings
WHERE tenant_id = $1
  AND (
       (channel_id IS NULL AND agent_id IS NULL)
    OR (channel_id = ANY($2) AND agent_id IS NULL)
    OR (agent_id = $3 AND workflow_id IS NULL AND step_key IS NULL)
    OR (agent_id = $3 AND workflow_id = $4 AND step_key IS NULL)
    OR (agent_id = $3 AND workflow_id = $4 AND step_key = $5)
  )
-- $2 = [category_id, channel_id] (either may be NULL), $3 = agent_id,
-- $4 = workflow_id, $5 = step_key
```

**Resolution reads ONLY the settings rows** (Decision 2 — no catalogue lookup, no default
fallback at read time). For a single key (`limits.*`): walk the chain from most specific
(rank 5) to most general (rank 0), first matching row wins, no hit = `Unset`.

```rust
pub struct Chain {
    pub category_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    /// The EXECUTING agent — a runtime parameter of the execution, not a static
    /// parent: workflow/step levels inherit from whoever runs them (P1 answered,
    /// Fred/Bob scenario below).
    pub agent_id: Uuid,
    pub workflow_id: Option<Uuid>,
    pub step_key: Option<String>,
}

/// Where the effective value of a key comes from. Values come from rows only.
pub enum SettingOrigin {
    /// A row of the chain, at this level.
    Level(SettingLevel),
    /// No row anywhere in the chain. First-class state, not an error (Decision 2):
    /// only possible for keys that seed no default row (e.g. `agent.model` before
    /// the user sets it). The consumer applies its own fallback (e.g. the provider
    /// default at call time).
    Unset,
}

pub struct ResolvedSetting {
    /// `None` exactly when `origin` is `Unset`.
    pub value: Option<serde_json::Value>,
    pub origin: SettingOrigin,
}

/// Resolves ONE key for the chain: walks the ranks from most specific to most
/// general, first matching row wins, `Unset` when no row matches. Reads only
/// the settings rows — never the catalogue (Decision 2).
#[must_use]
pub fn resolve_key(rows: &[SettingRow], chain: &Chain, key: SettingKey) -> ResolvedSetting
```

**Model family resolution (P1 answered — naming confirmed, semantics settled).** The model
keys are resolved as a **coherent pair per level**, and inheritance is **DYNAMIC**: the
chain's agent is the **executing agent**, a runtime parameter of the execution — not a
static parent. Walk ranks 5 → 3 (step → workflow → executing agent); the first rank whose
level carries a `*.model` row wins, and the model id **and** the `*.key` reference are read
from that **same rank** — pair coherence is enforced at write time (section 4: `L.model`
requires `L.key` at the same level, validated), so a model is never paired with a key from
another level. Workspace/category/channel never carry model keys (Decision 1).

**Romain's scenario (settles the semantics)** — a workspace has key A (several `secrets`
rows per provider are possible); agent Fred is set to `agent.model` = C on `agent.key` = A;
a workflow chains web search + writing, and its "recherche" step has the finer setting
`step.model` = B on `step.key` = B; the workflow and its other step have **no** setting:

- Fred executes the workflow → the workflow and the other step **inherit model C / key A
  from Fred** (the executing agent); the "recherche" step keeps its finer **model B /
  key B**.
- Agent Bob (`agent.model` = A, `agent.key` = A) executes the **same workflow** → he
  inherits **model A / key A**, except the "recherche" step which keeps **model B / key B**.

Same workflow, two executing agents, two different inherited model/key pairs; the step
override wins in both cases. When plugged (later — "do not plug model.default"
stands for now), the engine feeds the **existing call-time path**:
`Gateway::stream_for_key(pool, master_key, tenant_id, key_id, Turn { model: Some(model),
… })` — key referenced by its `secrets` row id, decrypted at call time, never client-side —
replacing `load_key`'s current heuristic (most recently updated secret of the tenant,
`sessions/execute.rs:493`). The fallback model, when present at the winning rank, is retried
via the same key reference (fallback across providers: later).

The engine resolves **once per execution** (in `sessions/execute.rs::run`, next to
`load_agent`), not per tool call nor per turn: a setting change applies to the next
execution, and the hot loop keeps its current cost. The `resolved` endpoint maps over the
catalogue keys for display, but every **value** it returns comes from a row (or is `Unset`)
— never from the catalogue.

**Seeding defaults (Decision 2).** Defaults live in the `settings` table as rows:

- **At workspace creation**: the signup path that creates the workspace
  (`auth::handlers::verify_code`) inserts, **in the same transaction**, one workspace-level
  row (all level columns NULL) per catalogue key whose `default` is `Some(v)`. Keys without
  a default get no row.
- **Existing workspaces — one-time backfill (P3, validated)**: in migration 1018
  itself, an idempotent `INSERT … SELECT` (section 8). Lazy seeding at boot/read stays
  rejected: it writes on read, spreads the seeding logic across the codebase, hides
  state, and Romain explicitly ruled out catalogue lookups at read time.
- **Rule going forward**: adding a catalogue key **with** a default requires an additive
  migration that backfills it (defaults live in the DB now; code cannot seed existing
  workspaces by itself). Adding a key **without** a default needs no migration.
- **Invariant maintained**: every workspace holds a workspace-level row for every key that
  has a default (creation seeding + backfill + reset-in-transaction on DELETE of a seeded
  row, P2 validated). `Unset` is therefore only reachable for keys **without** a default —
  exactly as Romain stated.

## 6. API endpoints

All under `/api/v1`, behind `require_auth`, tenant via `resolve_tenant` (same as secrets).
New handler module `crates/api/src/handlers/settings.rs`; DTOs in `shared::types` (or
`shared::settings`) with `ToSchema`, registered in `ApiDoc` components; the anti-drift test
`openapi_covers_all_rest_routes` in `routes.rs` gets the new paths; the desktop regenerates
its typed client with `pnpm gen`.

| Method | Path | Role |
| --- | --- | --- |
| `GET` | `/settings/catalog` | The **write-time reference** (Decision 2): every key with its wire name, description, allowed levels, seeded default (`null` when none), reference kind, merge behavior and value JSON schema. Drives the desktop forms and PUT validation. Never consulted at resolution time. |
| `GET` | `/settings` | All rows of the workspace (each carries its level columns, `key`, `value`, `updated_at`). Optional level filters (`channel_id`, `agent_id`, `workflow_id`, `step_key`) narrow to one level. Unknown keys are returned flagged `orphaned: true`. |
| `GET` | `/settings/resolved?category_id&channel_id&agent_id&workflow_id&step_key` | **Every rung is optional** (contract revised after review: a channel-only query must work — "what does this channel inherit via workspace / category"). Resolution runs over the rungs provided in the query, plus the workspace rung always as last resort; an empty query resolves at workspace level. For each catalogue key, the value **from the rows only**, with origin = the level of the winning row or `unset`. Per family: `limits.*` (allowed workspace → step) resolve over whichever provided rungs are allowed levels, most specific wins, workspace row as last resort, `unset` if nothing anywhere; the model family resolves **only** over the agent/workflow/step rungs present in the query, with pair coherence (model + key from the same rank) — when none of those rungs is provided (e.g. a channel-only query), the model family is `unset`: a channel has no model setting, that is correct, not an error. |
| `PUT` | `/settings/{key}` | Upsert at one level. Body: `{ value, channel_id?, agent_id?, workflow_id?, step_key? }`. Validates against the catalogue (write-time reference): key exists, value shape valid, reference valid, level allowed, target exists. Logs the change. |
| `DELETE` | `/settings/{key}?channel_id&agent_id&workflow_id&step_key` | Deletes the row at that level (a removed setting is deleted, R14). 404 when absent (Q6). Seeded default rows: reset-in-transaction (P2, validated — see below). Logs the change. Works on orphaned keys too. |

**Optional rungs (resolved endpoint contract, revised after review).** The engine always
resolves under an executing agent (section 5), but the `resolved` endpoint also serves
display use cases that have no agent context — e.g. "what does this channel inherit via
workspace / category". Every rung of the `Chain` is therefore optional: a rung absent
from the query matches no row, the workspace rung (no level column filled) always matches
as last resort. `limits.*` resolve over the provided rungs that are allowed levels for the
key, most specific wins, workspace as last resort, `unset` if nothing anywhere. The model
family resolves only over the agent/workflow/step rungs present in the query (pair
coherence per rank, section 5); with none of them provided it is `unset` — the consumer
then applies its own fallback (e.g. the provider default at call time). No 422 for a
missing `agent_id`.

**Level addressing** uses one shared `SettingTarget` DTO
(`{ channel_id?, agent_id?, workflow_id?, step_key? }`) with a `validate_shape()` method —
the exact pattern of `CreateChannel::validate_shape`:

- `channel_id` and `agent_id` are never both set (the CHECK of the table, checked up front
  for a clean 422);
- `workflow_id` requires `agent_id`; `step_key` requires `workflow_id`;
- all empty = workspace level.

**Validation order on PUT** (each failure is a typed error, never a 500):

1. `SettingKey::from_name` → else `setting.unknown_key` (422).
2. `SettingTarget::validate_shape` → else `setting.invalid_level` (422).
3. The level is in the key's `spec.levels` → else `setting.invalid_level` (422). E.g.
   `agent.model` at workspace/category/channel is refused (Decision 1); `limits.*` is
   accepted at every level (confirmed full chain).
4. `key.validate_value(value)` → else `setting.invalid_value` (422, clean English detail).
   Shape only: UUID for `*.key`, non-empty string for `*.model`.
5. **Reference check** (keys with `spec.references = SecretRow`, i.e. `*.key`): the
   referenced `secrets` row must exist and belong to the same tenant → else
   `setting.target_not_found` (422, detail "secret key <uuid> not found in this workspace").
6. **Model rules** (`*.model` / `*.model.fallback`, P1 answered): a `*.key` row must exist
   **at the same level** (validated) → else `setting.invalid_value` (422, detail
   "agent.model requires agent.key at the same level"); and the model id must belong to the
   provider carried by that referenced `secrets` row (gateway catalog check at write time —
   supersedes Q3's call-time-only validation for model keys; the call-time check remains a
   safety net). No `*.provider` key exists — the provider rides on the referenced row.
7. The target exists in this workspace (channel/agent lookup) → else
   `setting.target_not_found` (422). Checked before the insert so the composite FK never
   surfaces as a database error.
8. Upsert (`INSERT … ON CONFLICT (tenant_id, channel_id, agent_id, workflow_id, step_key, key)
   DO UPDATE SET value, updated_at`), then insert the `events` row.

**New `ErrorCode` variants** (wire values follow the existing dotted style):
`setting.unknown_key`, `setting.invalid_value`, `setting.invalid_level`,
`setting.target_not_found`, `setting.not_found` (404 on DELETE of an absent row, Q6).

**Event log on every write** (data model: "the global log records who changed what, the old
and the new value"): `category = "settings"`, `type = "changed"` / `"removed"`,
`actor_account_id` = the human, `data = { key, level: {…}, old_value, new_value }`. Settings
values are not secrets — a `*.key` value is a UUID **reference** (the `secret_id` pattern
already used in model events), never a ciphertext — so old and new values go in `data`. The
insert follows the inline pattern of `handlers/channels.rs:286`; if a second account-actor
call site appears, extract a helper then (no refactor of existing handlers in this chantier).

**DELETE of a seeded default row (P2, validated).** Deleting the seeded workspace-level row
of a key that has a default (e.g. `limits.tool_output_chars`) **resets it**: the DELETE
re-inserts the catalogue default row in the same transaction — delete means "reset to
default". This keeps the seeded invariant of section 5 (every workspace holds a row for
every defaulted key) and keeps `Unset` exclusive to keys without a default. DELETE of
override rows at other levels, and of rows for keys without a default, is a plain delete
(404 when absent, Q6).

## 7. Orphaned settings (R16)

Three orphan cases, three behaviors:

1. **Key removed from the registry** (a code change deletes a `SettingKey` variant). Rows
   stay in the table. Resolution only ever looks up known keys (the engine asks for keys it
   knows), so an orphan can never influence execution. `GET /settings` returns them flagged
   `orphaned: true`; `DELETE` still accepts them so a human can clean up. No automatic
   deletion: the log keeps the trace, deletion is a decision. A unit test asserts catalog
   completeness so a removed variant cannot silently strand rows without the test suite
   noticing the catalog change.
2. **Target archived** (channel or agent). Archiving never deletes the row, so the composite
   FK stays valid; the settings of an archived target are simply never resolved (chains only
   contain active targets). No cleanup needed now.
3. **Step removed when a workflow config is applied** (R16, builder block — deferred). When
   the apply path lands, it will flag settings whose `step_key` no longer exists in the new
   snapshot. `GET /settings` + the registry give it everything needed; nothing to build here.

## 8. Migration · one additive migration, both tables + default backfill (Q1, Decision 2)

The brief expected "none", but the code says otherwise: neither `settings` nor `secrets` has
a `channel_id` today (migration `1007` dropped `group_id` and its header explicitly defers
`channel_id` and the index widening to "the cascade UI"). Without it, category/channel
levels are impossible. **Q1 (answered): migration `1018` widens BOTH tables** — they share
the same cascade principle. **Decision 2:** the same migration also backfills the seeded
defaults of existing workspaces (P3, validated). Additive only, never editing an applied
migration:

```sql
-- settings
ALTER TABLE settings ADD COLUMN channel_id uuid;

ALTER TABLE settings ADD CONSTRAINT settings_channel_xor_agent CHECK (
    NOT (channel_id IS NOT NULL AND agent_id IS NOT NULL));
ALTER TABLE settings ADD CONSTRAINT settings_workflow_requires_agent CHECK (
    workflow_id IS NULL OR agent_id IS NOT NULL);
ALTER TABLE settings ADD CONSTRAINT settings_step_requires_workflow CHECK (
    step_key IS NULL OR workflow_id IS NOT NULL);

ALTER TABLE settings ADD CONSTRAINT settings_tenant_channel_fk
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id);
ALTER TABLE settings ADD CONSTRAINT settings_tenant_agent_fk
    FOREIGN KEY (tenant_id, agent_id) REFERENCES agents (tenant_id, id);

DROP INDEX idx_settings_unique;
CREATE UNIQUE INDEX idx_settings_unique ON settings
    (tenant_id, channel_id, agent_id, workflow_id, step_key, key) NULLS NOT DISTINCT;

-- secrets: same levels, same rules (Q1)
ALTER TABLE secrets ADD COLUMN channel_id uuid;

ALTER TABLE secrets ADD CONSTRAINT secrets_channel_xor_agent CHECK (
    NOT (channel_id IS NOT NULL AND agent_id IS NOT NULL));
ALTER TABLE secrets ADD CONSTRAINT secrets_workflow_requires_agent CHECK (
    workflow_id IS NULL OR agent_id IS NOT NULL);
ALTER TABLE secrets ADD CONSTRAINT secrets_step_requires_workflow CHECK (
    step_key IS NULL OR workflow_id IS NOT NULL);

ALTER TABLE secrets ADD CONSTRAINT secrets_tenant_channel_fk
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id);
ALTER TABLE secrets ADD CONSTRAINT secrets_tenant_agent_fk
    FOREIGN KEY (tenant_id, agent_id) REFERENCES agents (tenant_id, id);

DROP INDEX idx_secrets_unique;
CREATE UNIQUE INDEX idx_secrets_unique ON secrets
    (tenant_id, channel_id, agent_id, workflow_id, step_key, name) NULLS NOT DISTINCT;

-- Seed the defaults of EXISTING workspaces (Decision 2, P3 validated).
-- Runs after the ALTERs (the WHERE references channel_id). Idempotent.
INSERT INTO settings (tenant_id, key, value)
SELECT w.id, 'limits.tool_output_chars', '20000'::jsonb
FROM workspaces w
WHERE NOT EXISTS (
    SELECT 1 FROM settings s
    WHERE s.tenant_id = w.id
      AND s.key = 'limits.tool_output_chars'
      AND s.channel_id IS NULL AND s.agent_id IS NULL
      AND s.workflow_id IS NULL AND s.step_key IS NULL
);
```

Notes:

- Composite FKs are feasible today: `channels` and `agents` both carry
  `UNIQUE (tenant_id, id)`, and the codebase already uses this exact FK pattern everywhere
  (`1005`, `1012`). This implements the validated decision "explicit level columns, so the
  database checks that the target exists and belongs to the same workspace" — currently not
  enforced on `settings` at all.
- No FK on `workflow_id` (either table): the `workflows` table is deferred; the FK lands
  with that block. A `*.key` value references a `secrets` row by UUID: enforced at write
  time in the API (section 6, step 5) — a composite FK from a jsonb value is not possible,
  and the reference is validated on every write.
- Existing workspace-level rows on both tables (all level columns NULL) keep working
  unchanged under `NULLS NOT DISTINCT`. The `secrets` `id` / `provider` columns and
  `idx_secrets_id` are untouched.
- The backfill `INSERT` is idempotent (NOT EXISTS guard) and runs once, in the migration.
  **Rule going forward** (section 5): any future catalogue key with a default needs its own
  additive backfill migration; keys without a default need none.
- The schema change is all this chantier touches on `secrets`: its endpoints stay
  workspace-level as today. Q7 (answered): level-aware secrets endpoints are a follow-up.
- New sqlx queries require `cargo sqlx prepare` against the dev database so `.sqlx/` stays
  complete for `SQLX_OFFLINE=true` builds.

## 9. First consumers plugged in

1. **`limits.tool_output_chars` → the tools cap — PLUGGED (rev 8, as written).**
   `tools/mod.rs::OUTPUT_CHARS` stopped being a constant: `execute.rs` resolves
   the key once per execution (value from the rows — the seeded workspace-level
   `20000` unless overridden higher in the chain) and carries the cap in
   `ToolContext` (field `tool_output_chars: usize`); every tool truncates with
   `context.tool_output_chars`. With P2 validated (reset-in-transaction),
   `Unset` for a defaulted key is only reachable via a hand-edited DB; the
   consumer keeps a defensive fallback to the historical `20000`
   (`shared::cascade::resolve_usize` falls back when no row resolves or the
   value fails the key's write-time validation).
2. **`agent.model` / `agent.key` → the session engine — naming confirmed (P1), NOT plugged**
   ("do not plug model.default" stands). When plugged (later chantier), the
   cascade-resolved `*.key` reference — inherited dynamically from the executing agent
   (section 5, Fred/Bob scenario) — replaces `load_key` (`sessions/execute.rs:493`,
   currently the most recently updated secret of the tenant) and feeds the existing
   `Gateway::stream_for_key(key_id, Turn { model, … })` path — key referenced by its
   `secrets` row id, decrypted at call time; the model id comes from the same level's
   `*.model` row (pair coherence, section 5). The fate of the `agents.model` /
   `fallback_model` columns (migrated into `agent.model` rows and dropped, vs kept) is
   decided in that later plugging chantier — see section 12.
3. **`limits.monthly_budget`** is cataloged now (Q2) but has **no consumer in this
   chantier**: the circuit breaker that would sum the `events` log against it is a later
   block.
4. **`limits.max_agent_mentions` → the shared posting path's mention cap — PLUGGED
   (rev 8, addition not in the original proposal; deviation flagged in the revision 8
   note).** The key joins the catalogue (integer 1…100, seeded default 3 — the cap
   validated in docs/design-agent-tools.md Q6 — full chain like the other `limits.*`
   keys, migration `1019` backfills existing workspaces idempotently). The
   `MAX_AGENT_MENTIONS` constant of `crates/api/src/messages.rs` is gone:
   `messages::post` resolves the cap at mention-parse time, inside the caller's
   transaction, over the message's **channel chain** (channel → category →
   workspace; no agent rung — a per-message cap needs none), and
   `extract_mentions` takes the cap as a parameter. Defensive fallback to the
   validated 3 for hand-edited databases, same pattern as item 1.

Nothing else reads settings in this chantier: no desktop screen (a follow-up once the
endpoints exist — the catalog endpoint is designed to drive it), no guardian, no budget
enforcement.

## 10. Test plan (business logic only, `shared` + `api`, never UI)

- **`shared::settings`** (pure, no DB): every `SettingKey` variant has exactly one spec;
  wire names are unique; `from_name` round-trips every wire name and rejects unknown ones;
  `validate_value` accepts/rejects the boundary cases (`tool_output_chars` 0, 1, 200_000,
  200_001, non-integer, negative; `agent.model` empty, too long, non-string; `agent.key`
  non-UUID; `monthly_budget` negative, zero, non-number); every key that declares a default
  validates it against its own schema, and keys without a default (`agent.model`,
  `agent.key`, `monthly_budget`) are asserted `None`; `references = SecretRow` asserted on
  the `*.key` specs and nowhere else; level lists match the decisions (`agent.*` = agent
  only, confirmed P1; `limits.*` = full chain, confirmed); every spec has a
  non-empty description.
- **`shared::cascade::resolve_key`** (pure, no DB): most specific wins; origin channel beats
  category; agent beats channel; step beats workflow beats agent; a missing rank falls
  through to the next; workspace-only chain; direct channel (no category); automatic wake
  (no channel, agent only); `Unset` with `value = None` when no row matches (e.g.
  `agent.model` before the user sets it); values come from rows only — a catalogue default
  never appears at resolution (Decision 2); model-family resolution (P1 answered): pair
  coherence — model and key reference read from the same rank; **Fred/Bob scenario** — the
  same workflow executed by Fred (`agent.model` = C, `agent.key` = A) and by Bob
  (`agent.model` = A, `agent.key` = A) yields different inherited model/key at the workflow
  and non-overridden step ranks, while the "recherche" step override (model B / key B)
  wins in both cases; inheritance is dynamic, from the executing agent (a runtime
  parameter), never from a static parent; **optional rungs (revised resolved contract)** —
  channel-only query (`limits.*` inherit channel → category → workspace, agent rows do not
  match, model family `unset`), agent-only query (`limits.*` over agent → workspace, model
  pair from the agent rank, channel rows do not match), full chain (step row wins for
  `limits.*`, model pair from the step rank), empty query (workspace level: workspace rows
  win, model family `unset`).
- **`api::handlers::settings`** (pure validation paths): `SettingTarget::validate_shape`
  rejects channel+agent, workflow without agent, step without workflow; PUT rejects unknown
  key, invalid value, disallowed level (`agent.model` at workspace → 422
  `setting.invalid_level`; `limits.*` at any level → accepted); PUT `agent.key` with a
  non-UUID → 422 `setting.invalid_value`; the OpenAPI anti-drift test in `routes.rs` covers
  the five new paths.
- **Reference and model rules (P1 answered, DB-backed)**: PUT `agent.key` referencing an
  unknown UUID or another tenant's `secrets` row → 422 `setting.target_not_found`; PUT
  `agent.key` referencing a second `secrets` row of the same provider → accepted (the
  reference selects which key; several rows per provider are possible); PUT `agent.model`
  without an `agent.key` row at the same level → 422 `setting.invalid_value` (validated:
  `*.key` required at the same level); PUT `agent.model` with a model outside the referenced
  row's provider catalog → 422.
- **Seeding (Decision 2)**: workspace creation inserts exactly the defaulted keys' rows in
  the same transaction (and no row for `agent.model`/`agent.key`); the backfill migration is
  idempotent (NOT EXISTS guard).
- **DELETE (Q6, P2 validated)**: absent row → 404; seeded workspace-level row of a defaulted
  key → reset-in-transaction to the catalogue default (the row still exists afterwards with
  the default value); override rows → plain delete.
- **DB integration tests** (`FACTORY_TEST_DATABASE_URL`-gated, same pattern as
  `sessions/tests.rs`, disposable database): upsert at two levels then resolve — the most
  specific wins; the unique index refuses two rows at the same level and key, on both
  tables; the CHECK refuses a row with both `channel_id` and `agent_id`, on both tables; the
  composite FK refuses a channel of another workspace; a PUT logs its `events` row with old
  and new values. Skipped in CI like the existing ones.
- **`cargo xtask check`** stays green: `english_only`, `no_comments`, `module_isolation` on
  the new files; `cargo nextest run -p shared -p api` for the suite.

## 11. Out of scope (deferred, with reasons)

- Desktop settings screen (follow-up; the catalog + resolved endpoints are its contract).
- Level-aware `secrets` endpoints (Q7, answered: follow-up — the schema is widened in 1018
  per Q1, the endpoints stay workspace-level in this chantier).
- `permissions.*` keys (guardian not built), the `limits.monthly_budget` consumer (circuit
  breaker block), per-tool caps, `MergeBehavior::Sum` implementation.
- `workflow.*` / `step.*` model key variants (naming confirmed, P1; they join with the
  workflows block).
- Plugging the model keys as consumers and the fate of `agents.model` /
  `agents.fallback_model` columns (deferred to that later chantier; "do not plug
  model.default" stands for now — see section 12).
- Fallback across providers (needs its own key reference) — later, with the fallback path.
- Workflow/step-level writes in the UI (the levels exist in the API; workflows themselves
  are deferred).
- Any change to existing files beyond what the endpoints require (`routes.rs` registration,
  `handlers/mod.rs`, `error.rs` variants, `lib.rs` module, the workspace-creation seeding in
  the signup path) — and no existing migration is ever edited.

## 12. Romain's answers and decisions (2026-12-18), and points still pending

### Answered / decided — incorporated above

- **Q1 · Migration scope — BOTH tables.** Migration 1018 widens `settings` AND `secrets`
  (`channel_id`, CHECKs, composite FKs, widened unique index on both). Section 8.
- **Q2 · `limits.monthly_budget` — INCLUDED** in the initial catalogue, tension with the
  validated Dec 3rd decision (`connections.monthly_budget_cap`) flagged explicitly and a
  reconciliation proposed (section 4); `docs/data-model.md` amended at implementation time.
- **Q3 · Model key shape — bare model id; the model key has NO default** (no seeded row;
  `Unset` → provider default at call time). Romain confirmed the generalization (translated
  from dictation): "Not every catalogue setting necessarily has a default". Superseded in mechanism by
  Decision 2, and in validation by P1 (provider now known at write time via the
  referenced `secrets` row — model membership checked on PUT; call-time check kept as
  safety net).
- **Q6 · DELETE on absent row — 404**, consistent with the secrets endpoints.
- **Q7 · Level-aware `secrets` endpoints — follow-up.** Migration 1018 widens the `secrets`
  schema only; the endpoints stay workspace-level in this chantier.
- **limits.* levels — confirmed: workspace → step (the full chain)** for both limits keys.
- **Decision 1 · Key naming after the owning entity** (translated in section 4). Model setting
  only at agent/workflow/step, most specific wins, never at workspace/category/channel.
  Data-model amendment flagged. Exact key names: confirmed with P1 (below).
- **Decision 2 · Defaults are SEEDED rows, not catalogue lookups at read time** (translated in
  section 4). Incorporated in sections 3, 5, 6, 8, 10.
- **P1 · Model keys — ANSWERED (naming + resolution semantics).** Naming: **per-level keys
  (option B confirmed)** — `agent.model` / `agent.key` / `agent.model.fallback`, plus
  `workflow.*` and `step.*` (joining with the workflows block); option A (one key across
  levels) not retained — pair coherence. **No `*.provider` key**: "the key is already
  associated with a provider, no need for this reference". `*.key` **required at the same level**
  whenever `*.model` is set (validated). Several `secrets` rows per provider are possible —
  the `*.key` reference selects which one. **Resolution semantics settled by Romain's
  Fred/Bob scenario** (section 5): inheritance is **dynamic, from the executing agent** (a
  runtime parameter of the execution), never from a static parent; walk step → workflow →
  executing agent, first rank with a model row wins, model + key from the same rank. Verified
  against the code (section 1): `secrets` stores provider keys encrypted; the gateway
  references a key by its row id and decrypts at call time; the model handler logs
  `secret_id`; `load_key` currently picks the most recently updated secret. Incorporated in
  sections 2–6, 9, 10.
- **P2 · DELETE of a seeded workspace-level default row — VALIDATED: reset-in-transaction**
  to the catalogue default (delete = "reset to default"). Keeps the seeded invariant
  "every workspace holds a row for every defaulted key" and `Unset` exclusive to no-default
  keys. Sections 5, 6, 9, 10.
- **P3 · Backfill approach — VALIDATED.** Idempotent `INSERT … SELECT` in migration 1018
  (after the ALTERs), plus the rule that any future key with a default ships its own
  additive backfill migration. Lazy seeding at boot/read stays rejected. Sections 5 and 8.
- **P4 · `limits.*` key names — answered: unchanged in this chantier.** The owner-naming
  logic (Decision 1) does not rename `limits.tool_output_chars` / `limits.monthly_budget`
  now; can be revisited later, no impact here.

### Still open — none blocking this design

The design is **fully validated** by Romain (Q1–Q7, Decisions 1–2, P1–P4 all answered).
One sub-decision is deliberately **deferred to the future model-plugging chantier** (not
blocking this one): the fate of the `agents.model` / `agents.fallback_model` columns when
the model keys are eventually plugged — migrated into `agent.model` rows and dropped, vs
kept. The standing rule until then: "do not plug model.default" — model keys are
cataloged but not consumed, and the engine keeps reading the columns (section 9).
