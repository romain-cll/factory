-- ── December 7th redesign: drop `group_id` from settings and secrets ──
-- Levels are now channel (channel_id) → agent → workflow → step, per the data
-- model. For now the API only writes workspace level, so the unique indexes
-- collapse to (tenant_id, name) / (tenant_id, key); the channel_id column is
-- added with the cascade UI, the indexes will widen then (additive).

DROP INDEX IF EXISTS idx_secrets_unique;
DROP INDEX IF EXISTS idx_settings_unique;

ALTER TABLE secrets DROP COLUMN group_id;
ALTER TABLE settings DROP COLUMN group_id;

CREATE UNIQUE INDEX idx_secrets_unique ON secrets (tenant_id, name) NULLS NOT DISTINCT;
CREATE UNIQUE INDEX idx_settings_unique ON settings (tenant_id, key) NULLS NOT DISTINCT;
