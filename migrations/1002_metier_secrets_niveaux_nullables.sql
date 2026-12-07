-- A secret's workspace level = a row WITHOUT group_id (data model: "empty =
-- workspace level"). The PRIMARY KEY set in 1001 had made all level columns
-- NOT NULL, and DROP CONSTRAINT secrets_pkey does not remove these NOT NULL:
-- we make them explicitly nullable. The NULLS NOT DISTINCT unique index
-- already handles uniqueness with empty columns.
ALTER TABLE secrets ALTER COLUMN group_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN agent_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN workflow_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN step_key DROP NOT NULL;
