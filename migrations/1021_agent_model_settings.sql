-- Model-key plugging (docs/design-model-plugging.md, decision D4): the engine
-- now resolves the model family from the settings cascade (`agent.model`,
-- `agent.key`, `agent.model.fallback` at the agent level), so the
-- `agents.model` / `agents.fallback_model` columns are obsolete. This migration
-- backfills their data into `settings` rows first, then drops the columns.
--
-- Backfill rules:
-- - `agent.model` / `agent.model.fallback` copy the column values of every
--   agent that has one (agent-level rows; `ON CONFLICT DO NOTHING` keeps the
--   backfill idempotent against the widened unique index of migration 1018,
--   and never overwrites a row the API already wrote).
-- - `agent.key` is backfilled with the workspace's most recently updated
--   secret, mimicking the previous `load_key` behavior (`ORDER BY updated_at
--   LIMIT 1`), so agents configured through the columns keep working unchanged.
--   Only agents that got a model row get a key row: the pair resolves as one
--   coherent family (`shared::cascade::resolve_model`).
--
-- Known behavior change (decision D2, accepted): an agent whose `model` column
-- was empty previously ran on the provider default; it now fails with
-- `model.unset` until a model is configured through `PUT /api/v1/settings`.

INSERT INTO settings (tenant_id, key, value, agent_id)
SELECT tenant_id, 'agent.model', to_jsonb(model), id
FROM agents
WHERE model IS NOT NULL AND model <> ''
ON CONFLICT DO NOTHING;

INSERT INTO settings (tenant_id, key, value, agent_id)
SELECT tenant_id, 'agent.model.fallback', to_jsonb(fallback_model), id
FROM agents
WHERE fallback_model IS NOT NULL AND fallback_model <> ''
ON CONFLICT DO NOTHING;

INSERT INTO settings (tenant_id, key, value, agent_id)
SELECT a.tenant_id, 'agent.key', to_jsonb(s.id::text), a.id
FROM agents a
JOIN LATERAL (
    SELECT id FROM secrets
    WHERE tenant_id = a.tenant_id
    ORDER BY updated_at DESC
    LIMIT 1
) s ON true
WHERE a.model IS NOT NULL AND a.model <> ''
ON CONFLICT DO NOTHING;

ALTER TABLE agents DROP COLUMN model;
ALTER TABLE agents DROP COLUMN fallback_model;
