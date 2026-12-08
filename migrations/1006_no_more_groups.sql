-- ── December 7th redesign: remove `groups` for good ──
-- A category is now a channel (kind = 'category'), access goes through the
-- channel. The backfill in 1005 already turned every group into a category
-- channel (same id), so no data is lost: agents keep pointing at their
-- category through agents rows being workspace-level now (group_id dropped).
-- RLS policies that filtered on app.groupe are replaced by tenant-only ones,
-- the channel-membership filter lands with the agent runtime.

DROP POLICY IF EXISTS agents_tenant_group ON agents;
DROP POLICY IF EXISTS events_tenant_group ON events;

ALTER TABLE agents DROP COLUMN group_id CASCADE;
ALTER TABLE runs DROP COLUMN group_id CASCADE;
ALTER TABLE events DROP COLUMN group_id CASCADE;

DROP TABLE groups;

CREATE POLICY agents_tenant ON agents FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY events_tenant ON events FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
