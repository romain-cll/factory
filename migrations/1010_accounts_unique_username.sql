-- ── accounts.unique_username: rename of "username" so the uniqueness is explicit ──
-- The unique handle (UC) lives here; a non-unique display name may be added later
-- as a separate column. Mentions keep using the stable account uuid (<@uuid>).
ALTER TABLE accounts RENAME COLUMN username TO unique_username;
ALTER INDEX idx_accounts_username RENAME TO idx_accounts_unique_username;
