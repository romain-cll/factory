-- ── accounts.name is a display name, never the email ──
-- Signup used to copy the email into name. The handle is the name an account has
-- until someone gives it another one, and the email stays what it is: a login.

UPDATE accounts SET name = unique_username WHERE name = email;
