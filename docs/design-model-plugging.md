# Design · Model-key plugging — the engine consumes `agent.model` / `agent.key`

Status: **validated by Romain on 2026-12-31** (decisions D1–D4 below, taken in the
app-state review session). Implements the sub-decision deliberately deferred by
[design-settings-catalogue.md](./design-settings-catalogue.md) section 12 (the fate of
the `agents.model` / `agents.fallback_model` columns) and plugs the model family
catalogued in migration `1018` into the session engine.
Date: 2026-12-31. Author: design session with Romain.

## 1. What exists today (explored, not assumed)

- The model family is **catalogued and write-validated** since PR #50/#52:
  `agent.model`, `agent.key`, `agent.model.fallback` (levels: agent only),
  `PUT /api/v1/settings/{key}` enforces the secret reference
  (`ensure_secret_reference`) and the coherent pair (`ensure_model_pair`: a model
  requires its key at the same level, and the model id must belong to the provider
  carried by that key).
- The pure resolution **`shared::cascade::resolve_model` is implemented and tested**
  (coherent pair model+key+fallback from the same rank, defensive `Unset` when the
  key row is missing at the winning rank).
- The engine **does not consume any of it**: `crates/api/src/sessions/execute.rs`
  reads the `agents.model` column and picks the key with
  `SELECT id FROM secrets … ORDER BY updated_at LIMIT 1` — an arbitrary key, not
  tied to the agent nor to the model.
- The desktop Agents screen displays and edits the columns, not the settings.

## 2. Decisions (Romain, 2026-12-31)

- **D1 · Levels: agent only.** `agent.model` / `agent.key` / `agent.model.fallback`
  stay writable at the agent level only. The workflow/step keys remain catalogued
  for the workflows block; no workspace/category/channel default in this chantier.
- **D2 · `Unset` is an explicit error, not a provider default.** This **revises Q3
  of design-settings-catalogue.md** ("`Unset` → provider default at call time"):
  an execution whose chain resolves no model pair fails with the new stable code
  `model.unset` (422-shaped detail: "no model configured for this agent"), surfaced
  as the session's `error_code`. Known behavior change, accepted: an agent whose
  `agents.model` column was empty previously ran on the provider default; after
  migration `1021` it fails with `model.unset` until a model is configured.
- **D3 · The fallback model is wired now.** One automatic retry with
  `agent.model.fallback` (same key — the pair is coherent by construction) when the
  primary call fails with `provider.call_failed` **before any token was emitted**.
  Mid-stream failures keep today's behavior (the execution fails); configuration
  errors (`provider.unknown`, `secret.not_found`, validation) never trigger the
  fallback. Both calls are logged (`model/call` carries the model actually called).
- **D4 · The columns are dropped, after backfill.** Migration `1021` copies
  `agents.model` / `agents.fallback_model` into `agent.model` /
  `agent.model.fallback` rows (agent level, `ON CONFLICT DO NOTHING`), backfills
  `agent.key` with the workspace's most recently updated secret — mimicking the
  previous `load_key` behavior so already-configured agents keep working unchanged —
  then drops both columns. This resolves the deferred sub-decision of
  design-settings-catalogue.md section 12 ("migrated into rows and dropped, vs
  kept"): **dropped**. AGENTS.md is amended to state explicitly that migration
  immutability covers applied files, not the schema: a new migration may drop
  structures made obsolete by a replacement system, backfilling their data first.

## 3. Engine resolution (`crates/api/src/sessions/execute.rs`)

Once per execution, next to `resolve_tool_output_chars` (same pattern):

1. Build the session's `Chain` (origin channel, its category, the executing agent;
   no workflow/step rungs yet).
2. Load the rows of the three model-family keys in one query
   (`crates/api/src/settings.rs::load_model_family_rows`).
3. `resolve_model(rows, &chain)`:
   - `origin == Unset`, or a winning row whose value is not the expected shape
     (hand-edited database) → `AppError::coded(ErrorCode::ModelUnset, 422, …)`;
   - otherwise `model`, `key_id`, `fallback_model` feed the turn loop.
4. `load_key` (arbitrary most-recent secret) and the `agents.model` column reads
   are deleted. `load_agent` keeps its role (the agent exists and is not archived)
   but no longer selects model columns.

A setting change applies to the next execution; the hot loop keeps its resolved
pair, like every other consumer.

## 4. Fallback semantics (D3)

The turn loop calls the provider through one helper that owns the retry:

- attempt the primary model; on `provider.call_failed` with no token emitted yet
  and a fallback configured, log a warning and retry once with the fallback model
  (same `key_id`, re-projected prompt so `request.model` matches);
- a second failure, a mid-stream failure, or any non-provider error propagates as
  today and ends the execution as `failed` with its code;
- `stream_turn` reports whether any delta was emitted so the retry never duplicates
  ephemeral room frames.

## 5. Migration `1021` (backfill, then drop)

```sql
-- backfill agent.model / agent.model.fallback from the columns (agent level)
INSERT INTO settings (tenant_id, key, value, agent_id)
SELECT tenant_id, 'agent.model', to_jsonb(model), id FROM agents
WHERE model IS NOT NULL AND model <> ''
ON CONFLICT DO NOTHING;
-- same for 'agent.model.fallback' from fallback_model
-- backfill agent.key with the most recently updated secret of the workspace
-- (mimics the previous load_key; only for agents that got a model row)
INSERT INTO settings (tenant_id, key, value, agent_id)
SELECT a.tenant_id, 'agent.key', to_jsonb(s.id::text), a.id
FROM agents a
JOIN LATERAL (SELECT id FROM secrets WHERE tenant_id = a.tenant_id
              ORDER BY updated_at DESC LIMIT 1) s ON true
WHERE a.model IS NOT NULL AND a.model <> ''
ON CONFLICT DO NOTHING;
-- then drop the obsolete columns
ALTER TABLE agents DROP COLUMN model;
ALTER TABLE agents DROP COLUMN fallback_model;
```

The unique index `idx_settings_unique (tenant_id, channel_id, agent_id, workflow_id,
step_key, key) NULLS NOT DISTINCT` makes the backfill idempotent. Agents without a
model column value get no rows and fail with `model.unset` until configured (D2).

## 6. API and types

- `shared::types`: `Agent`, `CreateAgent`, `UpdateAgent` lose `model` /
  `fallback_model`; `crates/api/src/handlers/agents.rs` stops selecting and writing
  the columns. Model configuration moves entirely to `PUT /api/v1/settings/{key}`.
- Write order for clients (pair rule): `agent.key` first, then `agent.model`, then
  `agent.model.fallback`. `DELETE` on `agent.model` leaves the key row in place.
- New stable error code `model.unset` (`shared::error::ErrorCode::ModelUnset`),
  exported to TS/OpenAPI by the existing mechanism; the desktop maps it to
  `errors.model.unset`.

## 7. Desktop

The Agents screen replaces the column fields with a picker: key (from
`GET /api/v1/secrets`, masked) → provider deduced → model (from
`GET /api/v1/providers`, the provider's `models`) → optional fallback model. Writes
go through `PUT /api/v1/settings/{key}` at the agent level, in the order of
section 6. New i18n keys in `src/renderer/text/<locale>.ts`.

## 8. Tests (business logic only)

- api (DB-backed, `FACTORY_TEST_DATABASE_URL`): an execution resolves model+key from
  the agent-level rows; `Unset` fails with `model.unset`; a `provider.call_failed`
  before any token retries once with the fallback model and logs both calls; a
  mid-stream failure does not retry.
- shared: `resolve_model` is already covered; no change needed.

## 9. Docs impacted

- `docs/data-model.md`: the `agents` block loses the `model` / `fallback_model`
  columns; model choice is documented as living in the settings cascade (block 5/6).
- `docs/priorisation.md`: the "model keys stay cataloged but unplugged" note is
  replaced by the plugging record.
- `AGENTS.md`: migration rule clarified (D4).
- `docs/design-settings-catalogue.md`: Q3 and section 12 get a revision note pointing
  here (D2 revises Q3; D4 resolves the deferred sub-decision).
