-- Settings catalogue: cascade levels on settings AND secrets + seeded defaults.
-- Validated design: docs/design-settings-catalogue.md (revision 7).
--
-- Levels: a row targets either a category/channel (channel_id) or an agent and
-- below (agent_id, workflow_id, step_key), never both. The workspace level is a
-- row without any level column. Composite foreign keys make the database check
-- that the target exists and belongs to the same workspace. The unique indexes
-- widen to the full level columns (NULLS NOT DISTINCT: two empty level columns
-- count as equal).
--
-- Defaults are seeded rows (Decision 2): existing workspaces get one
-- workspace-level row per catalogue key that has a default, backfilled here
-- idempotently. New workspaces are seeded by the API at creation. Any future
-- catalogue key with a default ships its own additive backfill migration.

-- ── settings ────────────────────────────────────────────────────────────────
-- The 1001 primary key left the level columns NOT NULL (DROP CONSTRAINT does
-- not remove NOT NULL; migration 1002 applied the same fix to secrets only).
-- Without this the table accepts no row at all: the cascade levels need NULLs.
ALTER TABLE settings ADD COLUMN channel_id uuid;
ALTER TABLE settings ALTER COLUMN agent_id DROP NOT NULL;
ALTER TABLE settings ALTER COLUMN workflow_id DROP NOT NULL;
ALTER TABLE settings ALTER COLUMN step_key DROP NOT NULL;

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

-- ── secrets: same levels, same rules ────────────────────────────────────────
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

-- ── backfill seeded defaults for existing workspaces (idempotent) ────────────
-- Runs after the ALTERs: the WHERE clause references channel_id.
-- limits.tool_output_chars is the only catalogue key with a default today
-- (20000 characters, the historical tools::OUTPUT_CHARS cap).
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
