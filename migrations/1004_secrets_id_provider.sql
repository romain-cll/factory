--- ── secrets : id uuid exposé au client (le nom n'est qu'un libellé) + provider NOT NULL ──
--- Le provider est choisi dans la liste des providers intégrés à l'app (catalogue côté code,
--- exposé par GET /api/v1/providers). Backfill : une clé nommée mistral_api_key est mistral.
ALTER TABLE secrets ADD COLUMN id uuid NOT NULL DEFAULT uuidv7();
CREATE UNIQUE INDEX idx_secrets_id ON secrets (id);

ALTER TABLE secrets ADD COLUMN provider text;
UPDATE secrets SET provider = 'mistral' WHERE name = 'mistral_api_key' AND provider IS NULL;
ALTER TABLE secrets ALTER COLUMN provider SET NOT NULL;
