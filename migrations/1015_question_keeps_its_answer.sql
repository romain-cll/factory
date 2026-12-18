-- ── A question keeps its answer: one message, updated ──
-- The question is a card in the thread, not a bubble, and the answer it receives
-- is written into its own payload instead of a second message: the thread keeps
-- one trace of the exchange, and the card shows both sides.

UPDATE messages AS question
SET payload = jsonb_set(
    question.payload,
    '{answer}',
    jsonb_build_object(
        'text', answer.body,
        'by', answer.actor_account_id,
        'at', answer.created_at
    )
)
FROM messages AS answer
WHERE answer.kind = 'answer'
  AND question.kind = 'question'
  AND question.tenant_id = answer.tenant_id
  AND question.session_id = answer.session_id;

DELETE FROM messages WHERE kind = 'answer';

ALTER TABLE messages DROP CONSTRAINT messages_kind_check;
ALTER TABLE messages
    ADD CONSTRAINT messages_kind_check
    CHECK (kind IN ('text', 'question'));
