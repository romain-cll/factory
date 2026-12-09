-- ── accounts.username: unique handle, required at signup ──
-- Lets the auto-created workspace be named "<username>'s workspace" and lets
-- agents mention a user by name later (`<@username>`). Safe on a non-empty
-- database: nullable add, backfill from email, then NOT NULL + UNIQUE.

ALTER TABLE accounts ADD COLUMN username text;

UPDATE accounts SET username = split_part(email, '@', 1) WHERE username IS NULL;

ALTER TABLE accounts ALTER COLUMN username SET NOT NULL;
CREATE UNIQUE INDEX idx_accounts_username ON accounts (username);
