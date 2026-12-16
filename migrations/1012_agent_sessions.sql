-- ── Dec 14th redesign: `runs` becomes `agent_sessions` ───────────────────────
-- A session is the provider conversation of one agent in one thread. It owns the
-- transcript (what the provider read), the queue of what it was told but has not
-- integrated yet, and its status. `runs` disappears: the session is the
-- execution unit, and it runs one execution at a time.
--
-- 1. `agent_sessions` carries two jsonb documents whose shape lives in code
--    (`shared::transcript`), so a format change is not a migration.
-- 2. `messages` and `events` point at a session instead of a run.
-- 3. `messages.kind` goes back to `text`: an approval is a pending tool call.

ALTER TABLE messages ADD CONSTRAINT messages_tenant_channel_id_key UNIQUE (tenant_id, channel_id, id);

CREATE TABLE agent_sessions (
    tenant_id         uuid NOT NULL REFERENCES workspaces(id),
    id                uuid NOT NULL DEFAULT uuidv7(),
    channel_id        uuid,
    thread_root_id    uuid,
    agent_id          uuid NOT NULL,
    parent_session_id uuid,
    trace_id          uuid,
    kind              text NOT NULL DEFAULT 'agent' CHECK (kind IN ('agent', 'quarantine')),
    status            text NOT NULL DEFAULT 'queued'
                      CHECK (status IN ('queued', 'running', 'waiting_user', 'done', 'failed', 'cancelled')),
    error_code        text,
    error_message     text,
    pending_inputs    jsonb NOT NULL DEFAULT '{"version":1,"entries":[]}'::jsonb,
    transcript        jsonb NOT NULL DEFAULT '{"version":1,"entries":[]}'::jsonb,
    last_activity_at  timestamptz NOT NULL DEFAULT now(),
    created_at        timestamptz NOT NULL DEFAULT now(),
    archived_at       timestamptz,
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, agent_id) REFERENCES agents (tenant_id, id),
    FOREIGN KEY (tenant_id, channel_id) REFERENCES channels (tenant_id, id),
    FOREIGN KEY (tenant_id, channel_id, thread_root_id) REFERENCES messages (tenant_id, channel_id, id),
    FOREIGN KEY (tenant_id, parent_session_id) REFERENCES agent_sessions (tenant_id, id)
);

-- One session per (thread, agent) while it is alive: a second one is impossible,
-- which is what makes "the agent keeps its reasoning in this thread" true.
CREATE UNIQUE INDEX idx_agent_sessions_thread_agent
    ON agent_sessions (tenant_id, thread_root_id, agent_id)
    WHERE thread_root_id IS NOT NULL AND archived_at IS NULL;
CREATE INDEX idx_agent_sessions_channel ON agent_sessions (tenant_id, channel_id);
CREATE INDEX idx_agent_sessions_active
    ON agent_sessions (status) WHERE status IN ('queued', 'running', 'waiting_user');

ALTER TABLE agent_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE agent_sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY agent_sessions_tenant ON agent_sessions FOR ALL
    USING (tenant_id::text = current_setting('app.tenant', true))
    WITH CHECK (tenant_id::text = current_setting('app.tenant', true));

-- A run cannot become a session (it had no transcript), so the producing
-- reference is cleared rather than migrated.
ALTER TABLE messages DROP CONSTRAINT messages_run_fk;
ALTER TABLE messages RENAME COLUMN run_id TO session_id;
UPDATE messages SET session_id = NULL;
ALTER TABLE messages ADD CONSTRAINT messages_session_fk
    FOREIGN KEY (tenant_id, session_id) REFERENCES agent_sessions (tenant_id, id);

ALTER TABLE events RENAME COLUMN run_id TO session_id;
UPDATE events SET session_id = NULL;
ALTER TABLE events ADD CONSTRAINT events_session_fk
    FOREIGN KEY (tenant_id, session_id) REFERENCES agent_sessions (tenant_id, id);

ALTER TABLE messages DROP CONSTRAINT messages_kind_check;
UPDATE messages SET kind = 'text' WHERE kind <> 'text';
ALTER TABLE messages ADD CONSTRAINT messages_kind_check CHECK (kind = 'text');

DROP TABLE runs;
