-- Schéma métier V2 (propre) : remplace le brouillon 1000 (base de dev vide de données).
-- Aligné MCD : workspaces (= tenant_id), workspace_members, groups.visibility,
-- events partitionnée par mois, settings/secrets en cascade, agents version simple.
-- `workflows`, `configs`, `triggers`, `runs`, `channels`, `memories` : reportés (voir MCD).

DROP TABLE IF EXISTS black_box CASCADE;
DROP TABLE IF EXISTS workflows CASCADE;
DROP TABLE IF EXISTS agents CASCADE;
DROP TABLE IF EXISTS groups CASCADE;
DROP TABLE IF EXISTS tenants CASCADE;

-- ── workspaces : le tenant, id = tenant_id porté partout ───────────────────
CREATE TABLE workspaces (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    name        text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz
);

-- ── workspace_members : liaison compte ↔ workspace (owner seul en bêta) ────
CREATE TABLE workspace_members (
    tenant_id   uuid NOT NULL REFERENCES workspaces(id),
    account_id  uuid NOT NULL REFERENCES accounts(id),
    role        text NOT NULL DEFAULT 'owner' CHECK (role IN ('owner')),
    created_at  timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    PRIMARY KEY (tenant_id, account_id)
);

-- ── groups : frontière de partage, visibility shared|isolated ──────────────
CREATE TABLE groups (
    tenant_id   uuid NOT NULL REFERENCES workspaces(id),
    id          uuid NOT NULL DEFAULT uuidv7(),
    name        text NOT NULL,
    visibility  text NOT NULL DEFAULT 'shared' CHECK (visibility IN ('shared', 'isolated')),
    created_at  timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id)
);
CREATE INDEX idx_groups_tenant ON groups (tenant_id, id);

-- ── agents : version simple (config_id/snapshot reportés avec le bâtisseur) ─
CREATE TABLE agents (
    tenant_id      uuid NOT NULL REFERENCES workspaces(id),
    group_id       uuid NOT NULL,
    id             uuid NOT NULL DEFAULT uuidv7(),
    name           text NOT NULL,
    mission        text NOT NULL DEFAULT '',
    model          text,
    fallback_model text,
    status         text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'paused')),
    created_at     timestamptz NOT NULL DEFAULT now(),
    archived_at    timestamptz,
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, group_id) REFERENCES groups (tenant_id, id)
);
CREATE INDEX idx_agents_tenant_group ON agents (tenant_id, group_id);

-- ── events : journal global, append-only, partitionné par mois ─────────────
CREATE TABLE events (
    tenant_id        uuid NOT NULL REFERENCES workspaces(id),
    group_id         uuid,
    id               uuid NOT NULL DEFAULT uuidv7(),
    created_at       timestamptz NOT NULL DEFAULT now(),
    trace_id         uuid,
    run_id           uuid,
    actor_account_id uuid REFERENCES accounts(id),
    actor_agent_id   uuid,
    category         text NOT NULL,
    type             text NOT NULL,
    data             jsonb NOT NULL DEFAULT '{}'::jsonb,
    PRIMARY KEY (id, created_at)
) PARTITION BY RANGE (created_at);

CREATE TABLE events_2026_12 PARTITION OF events FOR VALUES FROM ('2026-12-01') TO ('2027-01-01');
CREATE TABLE events_2027_01 PARTITION OF events FOR VALUES FROM ('2027-01-01') TO ('2027-02-01');
CREATE TABLE events_2027_02 PARTITION OF events FOR VALUES FROM ('2027-02-01') TO ('2027-03-01');
CREATE TABLE events_default PARTITION OF events DEFAULT;

CREATE INDEX idx_events_tenant_group_created ON events (tenant_id, group_id, created_at DESC);
CREATE INDEX idx_events_model_cost ON events (tenant_id, created_at DESC) WHERE category = 'model';

-- ── settings : cascade par colonnes de niveau (workspace → groupe → agent → …) ──
CREATE TABLE settings (
    tenant_id   uuid NOT NULL REFERENCES workspaces(id),
    group_id    uuid,
    agent_id    uuid,
    workflow_id uuid,
    step_key    text,
    key         text NOT NULL,
    value       jsonb NOT NULL,
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, group_id, agent_id, workflow_id, step_key, key)
) ;
ALTER TABLE settings DROP CONSTRAINT settings_pkey;
CREATE UNIQUE INDEX idx_settings_unique ON settings (
    tenant_id, group_id, agent_id, workflow_id, step_key, key
) NULLS NOT DISTINCT;

-- ── secrets : chiffrés, clé maîtresse hors base, mêmes niveaux ─────────────
CREATE TABLE secrets (
    tenant_id   uuid NOT NULL REFERENCES workspaces(id),
    group_id    uuid,
    agent_id    uuid,
    workflow_id uuid,
    step_key    text,
    name        text NOT NULL,
    ciphertext  bytea NOT NULL,
    key_version integer NOT NULL DEFAULT 1,
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, group_id, agent_id, workflow_id, step_key, name)
);
ALTER TABLE secrets DROP CONSTRAINT secrets_pkey;
CREATE UNIQUE INDEX idx_secrets_unique ON secrets (
    tenant_id, group_id, agent_id, workflow_id, step_key, name
) NULLS NOT DISTINCT;

-- ── RLS métier : filtre sur app.tenant (+ app.groupe pour les contenus) ────
ALTER TABLE workspaces        ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspaces        FORCE ROW LEVEL SECURITY;
ALTER TABLE workspace_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace_members FORCE ROW LEVEL SECURITY;
ALTER TABLE groups            ENABLE ROW LEVEL SECURITY;
ALTER TABLE groups            FORCE ROW LEVEL SECURITY;
ALTER TABLE agents            ENABLE ROW LEVEL SECURITY;
ALTER TABLE agents            FORCE ROW LEVEL SECURITY;
ALTER TABLE events            ENABLE ROW LEVEL SECURITY;
ALTER TABLE events            FORCE ROW LEVEL SECURITY;
ALTER TABLE settings          ENABLE ROW LEVEL SECURITY;
ALTER TABLE settings          FORCE ROW LEVEL SECURITY;
ALTER TABLE secrets           ENABLE ROW LEVEL SECURITY;
ALTER TABLE secrets           FORCE ROW LEVEL SECURITY;

CREATE POLICY workspaces_tenant ON workspaces FOR ALL
    USING (id::text = current_setting('app.tenant', true))
    WITH CHECK (id::text = current_setting('app.tenant', true));
CREATE POLICY members_tenant ON workspace_members FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY groups_tenant ON groups FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY agents_tenant_group ON agents FOR ALL
    USING (
        tenant_id::text = current_setting('app.tenant', true)
        AND (current_setting('app.groupe', true) IS NULL OR group_id::text = current_setting('app.groupe', true))
    )
    WITH CHECK (
        tenant_id::text = current_setting('app.tenant', true)
        AND group_id::text = current_setting('app.groupe', true)
    );
CREATE POLICY events_tenant_group ON events FOR ALL
    USING (
        tenant_id::text = current_setting('app.tenant', true)
        AND (current_setting('app.groupe', true) IS NULL OR group_id::text = current_setting('app.groupe', true))
    )
    WITH CHECK (
        tenant_id::text = current_setting('app.tenant', true)
        AND (group_id IS NULL OR group_id::text = current_setting('app.groupe', true))
    );
CREATE POLICY settings_tenant ON settings FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY secrets_tenant ON secrets FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
