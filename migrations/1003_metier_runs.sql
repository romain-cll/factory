--- ── runs: state of a run (not a log, the detail is in events) ──
--- Data model block 3: statuses queued/running/waiting_validation/done/failed/cancelled.
--- Milestone 2: a run = an agent wake-up (kind 'agent'), stable fields set,
--- the other columns of the data model (parent_run_id, trigger_id, …) will be added as needed.
CREATE TABLE runs (
    tenant_id     uuid NOT NULL REFERENCES workspaces(id),
    group_id      uuid NOT NULL,
    id            uuid NOT NULL DEFAULT uuidv7(),
    created_at    timestamptz NOT NULL DEFAULT now(),
    trace_id      uuid,
    kind          text NOT NULL CHECK (kind IN ('agent', 'workflow', 'sub_agent', 'quarantine')),
    agent_id      uuid REFERENCES agents(id),
    workflow_id   uuid,
    status        text NOT NULL CHECK (status IN ('queued', 'running', 'waiting_validation', 'done', 'failed', 'cancelled')),
    error_code    text,
    error_message text,
    resumable     boolean NOT NULL DEFAULT false,
    started_at    timestamptz,
    ended_at      timestamptz,
    PRIMARY KEY (id),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, group_id) REFERENCES groups (tenant_id, id)
);
CREATE INDEX idx_runs_tenant_group ON runs (tenant_id, group_id, started_at DESC);
CREATE INDEX idx_runs_active ON runs (tenant_id, status) WHERE status IN ('queued', 'running', 'waiting_validation');
