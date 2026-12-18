-- ── agent_sessions.system_prompt: the instructions a session is born with ──
-- Assembled once, before the first execution, then never rewritten: editing an
-- agent must not re-instruct a session that already exists, and the text the
-- provider read stays auditable next to the transcript. The destination line is
-- deliberately not stored here: it is context derived from the session row, and
-- a session born without a thread must be able to acquire one.

ALTER TABLE agent_sessions ADD COLUMN system_prompt text;
