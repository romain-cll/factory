-- ── channels.parent_id: a channel may now live without a category ────────
-- The sidebar creates channels from the content area, where no category is
-- targeted, and deleting a category leaves its channels in place. A channel
-- with parent_id = NULL is an orphan row, listed above the categories.
-- `parent_kind` stays generated (NULL when there is no parent) and the composite
-- foreign key to channels (tenant_id, id, kind) tolerates the NULL parent.
ALTER TABLE channels DROP CONSTRAINT channels_check1;
ALTER TABLE channels ADD CONSTRAINT channels_parent_matches_kind
    CHECK (parent_id IS NOT NULL OR kind IN ('category', 'channel', 'direct'));
