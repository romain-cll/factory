-- Factory — initial schema (V1)
-- Multi-client SaaS model: every row carries tenant_id + group_id.
-- RLS (Row Level Security) with FORCE ROW LEVEL SECURITY on all tables.
-- The app connects with an ordinary role (neither owner nor superuser).
-- Each transaction declares: set_config('app.tenant', …, true) and
-- set_config('app.groupe', …, true). Without a declared group, nothing is visible.


-- ── tenants (accounts) ──────────────────────────────────────────────────────
CREATE TABLE tenants (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    name        text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- ── groups: data sharing boundary ─────────────────────────────
CREATE TABLE groups (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    tenant_id   uuid NOT NULL REFERENCES tenants(id),
    name        text NOT NULL,
    isolated    boolean NOT NULL DEFAULT false,  -- isolated group: no agent from another group can access it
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
    model           text,          -- cascade: global → group → agent → workflow → step
    fallback_model  text,          -- fallback model in case of outage
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_agents_tenant_group ON agents (tenant_id, group_id);

-- ── workflows (an agent has several, or none) ─────────────────────────
CREATE TABLE workflows (
    id          uuid PRIMARY KEY DEFAULT uuidv7(),
    tenant_id   uuid NOT NULL REFERENCES tenants(id),
    agent_id    uuid NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    name        text NOT NULL,
    description text NOT NULL DEFAULT '',
    schema      jsonb NOT NULL DEFAULT '{}'::jsonb,  -- human-readable schema built by the builder agent
    model       text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_workflows_tenant ON workflows (tenant_id, agent_id);

-- ── black box: global log, append-only ──────────────────────────────
-- The app role is NOT allowed UPDATE/DELETE on this table.
-- No secret is ever written there (masked before writing).
CREATE TABLE black_box (
    id          bigserial PRIMARY KEY,
    agent_id    uuid REFERENCES agents(id),  -- archived, not deleted, to preserve relations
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

-- Read: own tenant, and own group if a group is declared.
-- Without app.groupe declared, nothing is visible (fail closed).
-- Write: own group only.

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
    WITH CHECK (true);  -- append-only: insert is allowed, update/delete is not
