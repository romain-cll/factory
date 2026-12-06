-- Le niveau workspace d'un secret = une ligne SANS group_id (MCD : "vide = niveau
-- workspace"). Le PRIMARY KEY posé dans 1001 avait rendu toutes les colonnes de
-- niveau NOT NULL, et DROP CONSTRAINT secrets_pkey ne retire pas ces NOT NULL :
-- on les rend explicitement nullables. L'index unique NULLS NOT DISTINCT gère
-- déjà l'unicité avec des colonnes vides.
ALTER TABLE secrets ALTER COLUMN group_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN agent_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN workflow_id DROP NOT NULL;
ALTER TABLE secrets ALTER COLUMN step_key DROP NOT NULL;
