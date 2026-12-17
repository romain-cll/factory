-- ── A question and its answer live in the thread ──
-- A session is not meant to be read: people live in the thread. So what a session
-- asks, and what a person answered, are messages like any other - the session
-- stays the state (the open call), the message is the trace. `text` remains the
-- only kind an agent publishes.

ALTER TABLE messages DROP CONSTRAINT messages_kind_check;
ALTER TABLE messages
    ADD CONSTRAINT messages_kind_check
    CHECK (kind IN ('text', 'question', 'answer'));
