# Priorisation — ce qu'on construit, dans quel ordre

Source de vérité design : [modele-de-donnees.md](./modele-de-donnees.md) (MCD complet, statuts par table).

## Règles de priorisation (actées)

1. **On ne pose une table que si son contenu est stable à ~90%.** Les migrations sont additives ; ce qui enferme, c'est les renommages et les FK posées tôt vers des concepts flous. On pose le stable, on reporte le flou.
2. **Le MCD est la carte de tout** : aucune table ne sort du MCD sans y être documentée d'abord. Chaque table a un statut (`fait` / `bêta` / `après bêta` / `plus tard`).
3. **On sert le but, pas le MCD** : jalon 1 = un appel modèle journalisé avec son coût ; jalon 2 = un agent qui tourne seul.

## Ordre retenu (V1, acté le 2026-12-06)

| Ordre | Bloc | Tables | Statut |
|---|---|---|---|
| 1 | Core identité + auth | `accounts`, `auth_codes`, `sessions`, `devices`, `licenses` + login OTP Resend | ✅ fait (migrations `0001_core_init.sql`) |
| 2 | Socle métier | `workspaces`, `workspace_members`, `groups` (`visibility`) | ✅ fait (`1001_metier_v2.sql`) |
| 3 | Journal global | `events` (partitionnée par mois, `category`/`type`/`data`) | ✅ fait (`1001_metier_v2.sql`) |
| 4 | Cascade réglages | `settings` | ✅ fait (`1001_metier_v2.sql`) |
| 5 | Secrets chiffrés | `secrets` (`ciphertext`, `key_version`) | ✅ fait (`1001_metier_v2.sql`) |
| 6 | Agents (version simple) | `agents` sans `config_id`/`config_snapshot_id` | ✅ fait (`1001_metier_v2.sql`) — **en dernier car dépend des clés provider** |

Prochaine étape prévue : brancher une clé provider (Anthropic/Mistral) via `secrets`, puis premier appel modèle journalisé dans `events` (jalon 1).

## Reporté explicitement (statuts dans le MCD)

- `workflows`, `configs`/`config_snapshots` (bâtisseur), `triggers`, `connections`, `external_items`, `runs`/`run_steps`, `budget_reservations`, `channels`/`channel_members`/`messages`/`mentions`, `memories`, `group_access_grants`
- Raison : ces blocs sont susceptibles d'évoluer ; on les posera quand leur contenu sera stable, par migrations additives.
