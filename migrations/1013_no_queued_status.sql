-- ── No `queued` status: a session is born running ──
-- The session row is committed in the same transaction as the message that woke
-- it, and the execution starts right after that commit: the row has no
-- intermediate state to carry. What is queued is the *input*, in
-- `pending_inputs`, and the panel shows it as waiting to be read.
--
-- A `running` row whose execution never started stays true to the model: the
-- restart reconciliation already fails it with `session.interrupted`, which is
-- exactly what `queued` existed to say.

ALTER TABLE agent_sessions DROP CONSTRAINT agent_sessions_status_check;

UPDATE agent_sessions SET status = 'running' WHERE status = 'queued';

ALTER TABLE agent_sessions
    ADD CONSTRAINT agent_sessions_status_check
    CHECK (status IN ('running', 'waiting_user', 'done', 'failed', 'cancelled'));

ALTER TABLE agent_sessions ALTER COLUMN status SET DEFAULT 'running';

DROP INDEX idx_agent_sessions_active;
CREATE INDEX idx_agent_sessions_active
    ON agent_sessions (status) WHERE status IN ('running', 'waiting_user');
