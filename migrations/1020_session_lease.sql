-- Roadmap step 3 of docs/architecture-execution.md (decision D5): the execution
-- lease on `agent_sessions`. Additive only: every column is nullable or carries
-- a default, so existing rows keep their meaning.
--
-- `execution_id` identifies the current execution: set when an execution is
-- armed (claim, or the transaction that wakes a session), checked by the fenced
-- finish, so a late finish from a dead worker can never overwrite a newer
-- execution. `lease_owner` is the worker instance holding the lease and
-- `lease_expires_at` its deadline, heartbeated during the whole execution
-- (including provider streaming); a `running` row whose lease expired can be
-- handed over to another worker (claim branch b), one with a fresh lease
-- cannot. `replay_attempts` counts replays for the poison pill: created now,
-- enforced at claim time in roadmap step 6, never read before.
--
-- These columns are engine state, never displayed raw: the public `Session`
-- type and the OpenAPI schema keep reading `status` + `error_code` only
-- (docs/data-model.md, decision of 2026-12-30).

ALTER TABLE agent_sessions
    ADD COLUMN execution_id    uuid,
    ADD COLUMN lease_owner     uuid,
    ADD COLUMN lease_expires_at timestamptz,
    ADD COLUMN replay_attempts int NOT NULL DEFAULT 0;
