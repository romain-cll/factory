-- Schéma `core` : déployé PARTOUT (instance métier selfhost ET serveur central).
-- Tables d'identité et de transport, sans tenant_id : la RLS filtre sur account_id.
-- La clé privée de signature des licences ne vit jamais ici (hors ligne, éditeur).


-- ── accounts : seule table d'identité, un compte peut avoir plusieurs workspaces ──
CREATE TABLE accounts (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    email       text NOT NULL UNIQUE,
    name        text NOT NULL DEFAULT '',
    created_at  timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz
);

-- ── auth_codes : OTP email (envoyés via Resend, hashés en base) ────────────
CREATE TABLE auth_codes (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    email       text NOT NULL,
    code_hash   text NOT NULL,
    purpose     text NOT NULL DEFAULT 'login',
    attempts    integer NOT NULL DEFAULT 0,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_auth_codes_email ON auth_codes (email, expires_at DESC);

-- ── devices : un appareil lié à un compte, avec sa clé publique E2E ────────
CREATE TABLE devices (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    account_id  uuid NOT NULL REFERENCES accounts(id),
    platform    text NOT NULL,
    push_token  text,
    public_key  text NOT NULL,
    last_seen_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    revoked_at  timestamptz
);
CREATE INDEX idx_devices_account ON devices (account_id);

-- ── sessions : session de connexion d'un device ─────────────────────────────
CREATE TABLE sessions (
    id           uuid PRIMARY KEY DEFAULT uuidv7(),
    account_id   uuid NOT NULL REFERENCES accounts(id),
    device_id    uuid REFERENCES devices(id),
    refresh_hash text NOT NULL,
    expires_at   timestamptz NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    revoked_at   timestamptz
);
CREATE INDEX idx_sessions_account ON sessions (account_id, revoked_at);

-- ── licenses : clé de licence signée (Ed25519), dormant tant qu'aucune n'est émise ──
CREATE TABLE licenses (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    holder      text NOT NULL,
    plan        text NOT NULL,
    features    jsonb NOT NULL DEFAULT '[]'::jsonb,
    token_hash  text NOT NULL UNIQUE,
    issued_at   timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz,
    revoked_at  timestamptz
);

-- ── RLS core : filtre sur app.account, pas sur app.tenant ──────────────────
ALTER TABLE accounts  ENABLE ROW LEVEL SECURITY;
ALTER TABLE accounts  FORCE ROW LEVEL SECURITY;
ALTER TABLE auth_codes ENABLE ROW LEVEL SECURITY;
ALTER TABLE devices   ENABLE ROW LEVEL SECURITY;
ALTER TABLE devices   FORCE ROW LEVEL SECURITY;
ALTER TABLE sessions  ENABLE ROW LEVEL SECURITY;
ALTER TABLE sessions  FORCE ROW LEVEL SECURITY;
ALTER TABLE licenses  ENABLE ROW LEVEL SECURITY;

CREATE POLICY accounts_self ON accounts FOR SELECT
    USING (id::text = current_setting('app.account', true));
CREATE POLICY devices_self ON devices FOR ALL
    USING (account_id::text = current_setting('app.account', true))
    WITH CHECK (account_id::text = current_setting('app.account', true));
CREATE POLICY sessions_self ON sessions FOR ALL
    USING (account_id::text = current_setting('app.account', true))
    WITH CHECK (account_id::text = current_setting('app.account', true));
CREATE POLICY licenses_read ON licenses FOR SELECT USING (true);
CREATE POLICY auth_codes_none ON auth_codes FOR SELECT USING (false);
