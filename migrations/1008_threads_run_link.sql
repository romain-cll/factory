-- ── Dec 8th architecture decisions ──
-- 1. Drop `mentions`: not a source of truth, reconstructible by parsing
--    messages.body. The waking message is recorded on the run instead
--    (`runs.source_message_id`), the "my mentions" highlight parses on read.
-- 2. `messages.run_id`: the producing run (empty = human author).
-- 3. `runs.thread_root_id`: thread of the run (from the source message),
--    empty = channel level.

DROP TABLE mentions;

ALTER TABLE messages ADD COLUMN run_id uuid;
ALTER TABLE messages ADD CONSTRAINT messages_run_fk
    FOREIGN KEY (tenant_id, run_id) REFERENCES runs (tenant_id, id);

ALTER TABLE runs ADD COLUMN thread_root_id uuid;
ALTER TABLE runs ADD CONSTRAINT runs_thread_fk
    FOREIGN KEY (tenant_id, thread_root_id) REFERENCES messages (tenant_id, id);

ALTER TABLE runs ADD COLUMN source_message_id uuid;
ALTER TABLE runs ADD CONSTRAINT runs_source_message_fk
    FOREIGN KEY (tenant_id, source_message_id) REFERENCES messages (tenant_id, id);
