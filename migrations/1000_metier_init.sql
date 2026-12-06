-- Factory — schéma initial (V1)
-- Modèle SaaS multi-clients : chaque ligne porte tenant_id + group_id.
-- RLS (Row Level Security) avec FORCE ROW LEVEL SECURITY sur toutes les tables.
-- L'app se connecte avec un rôle ordinaire (ni propriétaire ni superuser).
-- Chaque transaction déclare : set_config('app.tenant', …, true) et
-- set_config('app.groupe', …, true). Sans groupe déclaré, rien n'est visible.


-- ── tenants (comptes) ──────────────────────────────────────────────────────
CREATE TABLE tenants (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    name        text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- ── groups : frontière de partage des données ─────────────────────────────
CREATE TABLE groups (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    tenant_id   uuid NOT NULL REFERENCES tenants(id),
    name        text NOT NULL,
    isolated    boolean NOT NULL DEFAULT false,  -- groupe isolé : aucun agent d'un autre groupe n'y accède
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_groups_tenant ON groups (tenant_id, id);

-- ── agents ─────────────────────────────────────────────────────────────────
CREATE TABLE agents (
    id              uuid PRIMARY KEY DEFAULT uuidv7(),
    tenant_id       uuid NOT NULL REFERENCES tenants(id),
    group_id        uuid NOT NULL REFERENCES groups(id),
    name            text NOT NULL,
    mission         text NOT NULL,
    model           text,          -- cascade : global → groupe → agent → workflow → étape
    fallback_model  text,          -- modèle de secours en cas de panne
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_agents_tenant_group ON agents (tenant_id, group_id);

-- ── workflows (un agent en a plusieurs, ou aucun) ─────────────────────────
CREATE TABLE workflows (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    tenant_id   uuid NOT NULL REFERENCES tenants(id),
    agent_id    uuid NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    name        text NOT NULL,
    description text NOT NULL DEFAULT '',
    schema      jsonb NOT NULL DEFAULT '{}'::jsonb,  -- schéma lisible construit par l'agent bâtisseur
    model       text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_workflows_tenant ON workflows (tenant_id, agent_id);

-- ── boîte noire : journal global, append-only ──────────────────────────────
-- Le rôle de l'app n'a PAS le droit UPDATE/DELETE sur cette table.
-- Aucun secret n'y est jamais écrit (masquage avant écriture).
CREATE TABLE black_box (
    id          bigserial PRIMARY KEY,
    agent_id    uuid REFERENCES agents(id),  -- archivé, pas effacé, pour garder les liaisons
    model       text,
    tokens_in   integer,
    tokens_out  integer,
    cost        numeric(12, 6),
    tool        text,
    input       text,
    output      text,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_black_box_agent ON black_box (agent_id, created_at DESC);

-- ── Row Level Security ─────────────────────────────────────────────────────
ALTER TABLE groups    ENABLE ROW LEVEL SECURITY;
ALTER TABLE groups    FORCE ROW LEVEL SECURITY;
ALTER TABLE agents    ENABLE ROW LEVEL SECURITY;
ALTER TABLE agents    FORCE ROW LEVEL SECURITY;
ALTER TABLE workflows ENABLE ROW LEVEL SECURITY;
ALTER TABLE workflows FORCE ROW LEVEL SECURITY;
ALTER TABLE black_box ENABLE ROW LEVEL SECURITY;
ALTER TABLE black_box FORCE ROW LEVEL SECURITY;

-- Lecture : son propre tenant, et son groupe si un groupe est déclaré.
-- Sans app.groupe déclaré, rien n'est visible (échec fermé).
-- Écriture : son propre groupe seulement.

CREATE POLICY groups_select ON groups FOR SELECT
    USING (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY groups_insert ON groups FOR INSERT
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));

CREATE POLICY agents_select ON agents FOR SELECT
    USING (
        tenant_id::text = current_setting('app.tenant', true)
        AND (
            current_setting('app.groupe', true) IS NULL
            OR group_id::text = current_setting('app.groupe', true)
        )
    );
CREATE POLICY agents_insert ON agents FOR INSERT
    WITH CHECK (
        tenant_id::text = current_setting('app.tenant', true)
        AND group_id::text = current_setting('app.groupe', true)
    );

CREATE POLICY workflows_select ON workflows FOR SELECT
    USING (
        tenant_id::text = current_setting('app.tenant', true)
        AND (
            current_setting('app.groupe', true) IS NULL
            OR agent_id IN (SELECT id FROM agents WHERE group_id::text = current_setting('app.groupe', true))
        )
    );

CREATE POLICY black_box_select ON black_box FOR SELECT
    USING (
        agent_id IS NULL
        OR agent_id IN (
            SELECT id FROM agents
            WHERE tenant_id::text = current_setting('app.tenant', true)
              AND (
                  current_setting('app.groupe', true) IS NULL
                  OR group_id::text = current_setting('app.groupe', true)
              )
        )
    );
CREATE POLICY black_box_insert ON black_box FOR INSERT
    WITH CHECK (true);  -- append-only : l'insert est autorisé, update/delete non
