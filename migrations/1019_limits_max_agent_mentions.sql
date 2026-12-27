-- Backfill the seeded default of limits.max_agent_mentions, a catalogue key
-- added after migration 1018. Per the rule of docs/design-settings-catalogue.md
-- (section 5), any new catalogue key with a default ships its own additive
-- backfill migration: defaults live in the settings table as rows, so existing
-- workspaces get one workspace-level row here, idempotently (the NOT EXISTS
-- guard skips a workspace that already holds the row, whatever its value).
-- New workspaces are seeded by the API at creation.
--
-- The default is 3: the validated cap of agent mentions one posted message
-- wakes (docs/design-agent-tools.md, Q6), plugged into the shared posting path.

INSERT INTO settings (tenant_id, key, value)
SELECT w.id, 'limits.max_agent_mentions', '3'::jsonb
FROM workspaces w
WHERE NOT EXISTS (
    SELECT 1 FROM settings s
    WHERE s.tenant_id = w.id
      AND s.key = 'limits.max_agent_mentions'
      AND s.channel_id IS NULL AND s.agent_id IS NULL
      AND s.workflow_id IS NULL AND s.step_key IS NULL
);
