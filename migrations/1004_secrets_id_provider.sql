--- ── secrets: uuid id exposed to the client (the name is only a label) + provider NOT NULL ──
--- The provider is chosen from the list of providers built into the app (catalog on the code
--- side, exposed by GET /api/v1/providers). Backfill: a key named mistral_api_key is mistral.
ALTER TABLE secrets ADD COLUMN id uuid NOT NULL DEFAULT uuidv7();
CREATE UNIQUE INDEX idx_secrets_id ON secrets (id);

ALTER TABLE secrets ADD COLUMN provider text;
UPDATE secrets SET provider = 'mistral' WHERE name = 'mistral_api_key' AND provider IS NULL;
ALTER TABLE secrets ALTER COLUMN provider SET NOT NULL;
