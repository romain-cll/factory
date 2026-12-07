# Migrations

A single flat folder (sqlx CLI is not recursive); the `core` / `metier` schema split lives in the **file name** and the **version range**:

- `NNNN_core_*.sql` — identity and transport (accounts, auth_codes, sessions, devices, licenses). Versions **< 1000**. Deployed **everywhere**: self-hosted business instance **and** central server (relay). RLS on `app.account`.
- `NNNN_metier_*.sql` — the whole business model (workspaces, groups, agents, …, events). Versions **>= 1000**. Deployed **only** on the instance that hosts the data (embedded desktop / self-host / dedicated enterprise instance).

Selective deployment (central server): copy only the `*_core_*.sql` files.

Migrations run at API startup (`cargo run -p api`). From the CLI: `sqlx migrate run` from the repo root.
