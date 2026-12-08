-- ── Block 4 (messaging): channels, channel_members, messages, mentions ──
-- Data model, December 7th redesign: Discord-style model, a category is a channel
-- with kind = 'category'. `groups` stays for now (the API still reads group_id);
-- each existing group is backfilled as a category channel reusing its id, so
-- agents.group_id already points at its category channel.
-- channel_id on runs/events lets the next increment log into the origin channel.
-- RLS: tenant filter only for now, the channel-membership filter lands with the
-- agent runtime (app.account / app.agent settings), like settings/secrets today.

-- ── channels: category | channel | direct in one table ──────────────────
CREATE TABLE channels (
    tenant_id   uuid NOT NULL REFERENCES workspaces(id),
    id          uuid NOT NULL DEFAULT uuidv7(),
    kind        text NOT NULL CHECK (kind IN ('category', 'channel', 'direct')),
    parent_id   uuid,
    parent_kind text GENERATED ALWAYS AS (CASE WHEN parent_id IS NOT NULL THEN 'category'::text END) STORED,
    name        text,
    is_private  boolean NOT NULL DEFAULT false,
    created_at  timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, id, kind),
    CHECK (kind <> 'category' OR parent_id IS NULL),
    CHECK (parent_id IS NOT NULL OR kind IN ('category', 'direct')),
    CHECK (kind <> 'direct' OR name IS NOT NULL),
    FOREIGN KEY (tenant_id, parent_id, parent_kind) REFERENCES channels (tenant_id, id, kind)
);
CREATE INDEX idx_channels_tenant ON channels (tenant_id, id);
CREATE INDEX idx_channels_parent ON channels (tenant_id, parent_id);

-- ── channel_members: accounts and agents, one of the two per row ────────
CREATE TABLE channel_members (
    tenant_id  uuid NOT NULL REFERENCES workspaces(id),
    channel_id uuid NOT NULL,
    account_id uuid REFERENCES accounts(id),
    agent_id   uuid REFERENCES agents(id),
    member_id  uuid GENERATED ALWAYS AS (COALESCE(account_id, agent_id)) STORED,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, channel_id, member_id),
    CHECK (num_nonnulls(account_id, agent_id) = 1),
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id),
    FOREIGN KEY (tenant_id, agent_id) REFERENCES agents (tenant_id, id)
);
CREATE INDEX idx_channel_members_agent ON channel_members (tenant_id, agent_id);

-- ── messages: content, not the log (the log only notes the message id) ──
CREATE TABLE messages (
    tenant_id        uuid NOT NULL REFERENCES workspaces(id),
    id               uuid NOT NULL DEFAULT uuidv7(),
    channel_id       uuid NOT NULL,
    thread_root_id   uuid,
    actor_account_id uuid REFERENCES accounts(id),
    actor_agent_id   uuid REFERENCES agents(id),
    kind             text NOT NULL DEFAULT 'text' CHECK (kind IN ('text', 'approval_request', 'approval_response')),
    body             text NOT NULL DEFAULT '',
    payload          jsonb NOT NULL DEFAULT '{}'::jsonb,
    external_origin  boolean NOT NULL DEFAULT false,
    created_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id),
    CHECK (num_nonnulls(actor_account_id, actor_agent_id) = 1),
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id),
    FOREIGN KEY (tenant_id, thread_root_id) REFERENCES messages (tenant_id, id),
    FOREIGN KEY (tenant_id, actor_agent_id) REFERENCES agents (tenant_id, id)
);
CREATE INDEX idx_messages_channel ON messages (channel_id, thread_root_id, created_at);
CREATE INDEX idx_messages_tenant ON messages (tenant_id, channel_id);

-- ── mentions: extracted on write, a mention wakes an agent (run_id) ─────
CREATE TABLE mentions (
    tenant_id  uuid NOT NULL REFERENCES workspaces(id),
    channel_id uuid NOT NULL,
    message_id uuid NOT NULL,
    agent_id   uuid NOT NULL,
    run_id     uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, message_id, agent_id),
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id),
    FOREIGN KEY (tenant_id, message_id) REFERENCES messages (tenant_id, id),
    FOREIGN KEY (tenant_id, agent_id) REFERENCES agents (tenant_id, id),
    FOREIGN KEY (tenant_id, run_id) REFERENCES runs (tenant_id, id)
);
CREATE INDEX idx_mentions_agent ON mentions (tenant_id, agent_id);

-- ── channel_id on runs and events (origin channel, empty = outside) ─────
ALTER TABLE runs ADD COLUMN channel_id uuid;
ALTER TABLE runs ADD CONSTRAINT runs_channel_fk
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id);
CREATE INDEX idx_runs_channel ON runs (tenant_id, channel_id);

ALTER TABLE events ADD COLUMN channel_id uuid;
ALTER TABLE events ADD CONSTRAINT events_channel_fk
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id);

-- ── RLS: tenant filter (channel-membership filter with the agent runtime) ─
ALTER TABLE channels ENABLE ROW LEVEL SECURITY;
ALTER TABLE channels FORCE ROW LEVEL SECURITY;
ALTER TABLE channel_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE channel_members FORCE ROW LEVEL SECURITY;
ALTER TABLE messages ENABLE ROW LEVEL SECURITY;
ALTER TABLE messages FORCE ROW LEVEL SECURITY;
ALTER TABLE mentions ENABLE ROW LEVEL SECURITY;
ALTER TABLE mentions FORCE ROW LEVEL SECURITY;

CREATE POLICY channels_tenant ON channels FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY channel_members_tenant ON channel_members FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY messages_tenant ON messages FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));
CREATE POLICY mentions_tenant ON mentions FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));

-- ── Backfill: each existing group becomes a category channel (same id) ──
INSERT INTO channels (tenant_id, id, kind, name)
SELECT tenant_id, id, 'category', name FROM groups;

INSERT INTO channel_members (tenant_id, channel_id, account_id)
SELECT wm.tenant_id, g.id, wm.account_id
FROM workspace_members wm
JOIN groups g ON g.tenant_id = wm.tenant_id;

INSERT INTO channel_members (tenant_id, channel_id, agent_id)
SELECT tenant_id, group_id, id FROM agents;
