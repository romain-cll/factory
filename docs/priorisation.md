# Prioritization — what we build, in what order

Design source of truth: [modele-de-donnees.md](./modele-de-donnees.md) (full data model, per-table statuses).

## Prioritization rules (locked)

1. **We only create a table when its content is ~90% stable.** Migrations are additive; what locks us in is renames and FKs placed early toward fuzzy concepts. We create the stable, we defer the fuzzy.
2. **The data model is the map of everything**: no table exists outside the data model without being documented there first. Each table has a status (`done` / `beta` / `after beta` / `later`).
3. **We serve the goal, not the data model**: milestone 1 = a logged model call with its cost; milestone 2 = an agent that runs on its own.

## Adopted order (V1, locked on 2026-12-06)

| Order | Block | Tables | Status |
|---|---|---|---|
| 1 | Core identity + auth | `accounts`, `auth_codes`, `sessions`, `devices`, `licenses` + Resend OTP login | ✅ done (migration `0001_core_init.sql`) |
| 2 | Business foundation | `workspaces`, `workspace_members`, `groups` (`visibility`) | ✅ done (`1001_metier_v2.sql`) |
| 3 | Global event log | `events` (partitioned by month, `category`/`type`/`data`) | ✅ done (`1001_metier_v2.sql`) |
| 4 | Settings cascade | `settings` | ✅ done (`1001_metier_v2.sql`) |
| 5 | Encrypted secrets | `secrets` (`ciphertext`, `key_version`) | ✅ done (`1001_metier_v2.sql`) |
| 6 | Agents (simple version) | `agents` without `config_id`/`config_snapshot_id` | ✅ done (`1001_metier_v2.sql`) — **last because it depends on provider keys** |

✅ Done (2026-12-06): `POST`/`GET /api/v1/secrets` endpoints — AES-256-GCM encryption, master key read from `FACTORY_SECRETS_MASTER_KEY` (outside the DB, outside the repo), value never returned nor logged. Migration `1002`: `secrets` level columns made nullable (workspace level = row without `group_id`, see data model).

✅ Done (2026-12-06): GPUI client — OTP login (email → code → session persisted in `~/.factory/session.json`), "secrets" screen to save a provider key (e.g. `mistral_api_key`) via `POST /api/v1/secrets`, masked list. Note: with `RESEND_API_KEY` set, the OTP goes out by email (Resend account); without it, it is logged by the API (dev mode).

✅ Done (2026-12-06): UI migration to **gpui-kit 0.12.0** (exact pin) + design system `crates/app-design` (the only crate allowed to import gpui-kit, xtask lint `ui_isolation`: rules R1/R4/R5 in `docs/ui.md`). Login + secrets screen migrated, native text field (`AppInput`), dark theme via semantic tokens. Vendored reference: `docs/reference/gpui-kit` (submodule).

Next step: first logged model call in `events` (milestone 1) — the server decrypts the provider secret at call time, the client never sees it.

## Explicitly deferred (statuses in the data model)

- `workflows`, `configs`/`config_snapshots` (builder), `triggers`, `connections`, `external_items`, `runs`/`run_steps`, `budget_reservations`, `channels`/`channel_members`/`messages`/`mentions`, `memories`, `group_access_grants`
- Reason: these blocks are likely to evolve; we will create them when their content is stable, via additive migrations.
