# Factory

Orchestrator of autonomous AI agents. Rust monorepo (Cargo workspace) + Electron/React desktop in `apps/` (React Native mobile scaffold later).

Design: [docs/priorisation.md](docs/priorisation.md) (build order) · [docs/data-model.md](docs/data-model.md) (full data model) · [docs/architecture-execution.md](docs/architecture-execution.md) (execution engine) · [docs/self-hosting.md](docs/self-hosting.md) (operations runbook). Code rules: [AGENTS.md](AGENTS.md).

## Architecture

```
factory/
├── Cargo.toml            # Cargo workspace
├── crates/
│   ├── api/              # HTTP/WS API + worker loop — Axum + Tokio + sqlx (Postgres + pgmq)
│   ├── shared/           # Business types + typed errors (thiserror), shared by api/desktop
│   └── xtask/            # Task runner + linters (cargo xtask check)
├── apps/                 # pnpm workspace — all frontends (TS)
│   ├── desktop/          # Desktop client — Electron + React + shadcn
│   └── mobile/           # React Native scaffold (later)
├── migrations/           # sqlx migrations (RLS, black box, etc.)
├── hooks/                # Git hooks (commit-msg, pre-push)
├── docs/                 # Design docs + self-hosting runbook
├── .sqlx/                # Offline-verified queries (cargo sqlx prepare)
├── config/               # default.toml + development/production.toml (+ local.toml git-ignored)
├── docker-compose.yml    # Postgres (+ API), identical local and VPS
├── Dockerfile            # API image
└── Dockerfile.postgres   # Dev Postgres image with the pgmq extension
```

## Runtime roles & durable queue

One binary, role selected by `FACTORY_ROLE` (default `all`): `api` (HTTP/WS + enqueue), `worker` (dequeues and runs executions), `all` (both — the solo default, one command). Wake-ups go through a durable **pgmq** queue inside Postgres — the **pgmq extension is mandatory** (the dev image `Dockerfile.postgres` ships it). See [docs/self-hosting.md](docs/self-hosting.md) for installation, split/cloud topology, backups, tuning and zero-downtime rolling deployments.

Code rules: `cargo clippy -- -D warnings` blocking, no `unwrap()` outside tests, all incoming data validated with serde, typed errors (`thiserror`), `cargo fmt` mandatory.

## Prerequisites

```bash
# Rust + components
rustup component add clippy rustfmt
cargo install sqlx-cli --no-default-features --features postgres
cargo install cargo-watch

# Desktop client (apps/): Node 24 + pnpm 10
```

## Local setup

```bash
# 1. Postgres (Docker) — exposed on 127.0.0.1:5433
#    (5432 is already taken by another local Postgres on this machine)
docker compose up -d postgres     # Postgres 18 (port 5434, read from .env)
# The .env variables are exported automatically into the shell thanks to direnv
# (brew install direnv, zsh hook, `direnv allow` at the root — already done here)

# 2. Database + migrations
sqlx database create
sqlx migrate run

# 3. API (http://127.0.0.1:8080) — in one terminal
cargo run -p api                  # DATABASE_URL is already in the environment (direnv)

# 4. Desktop (Electron) — in another terminal
cd apps/desktop && pnpm dev
```

Without a database available at compile time, use sqlx offline mode:
`SQLX_OFFLINE=true cargo check` (queries are in `.sqlx/`).

## Useful commands

```bash
cargo check --workspace                        # quick compile check
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings   # blocking lint
cargo fmt --all                                # formatting
cargo watch -x run -p api                      # auto reload during dev
cargo sqlx prepare --workspace -- --all-targets # regenerate .sqlx/ after a migration (with test targets, or their queries are pruned)
cargo run -p xtask -- check                    # fmt + clippy + linters + tests (what the pre-push hook runs)
```

### Tests that need a database

CI runs nextest with `SQLX_OFFLINE=true` and **no Postgres**, so the tests that
exercise a real database are skipped there: they start with no
`FACTORY_TEST_DATABASE_URL` in the environment and return early. Run them locally
against a disposable database, never the development one:

```bash
docker compose exec -T postgres createdb -U factory factory_test
set -a && . ./.env && set +a
cargo nextest run -p api
```

`FACTORY_TEST_DATABASE_URL` sits in `.env` (git-ignored) and points at the
`factory_test` database of the same Postgres container; the tests apply the
migrations themselves. Each test seeds its own workspace with fresh ids and
never deletes it, so drop and recreate `factory_test` when it grows. Today:
`crates/api/src/sessions/tests.rs` (mention to published answer, inputs queued
during a turn, tool loop, restart, stop) and `crates/api/src/queue.rs` (the pgmq
queue; its tests install the extension themselves, so the disposable
database needs no manual setup).

## Deployment (identical local → VPS)

```bash
docker compose up -d           # Postgres + API
```

In beta, nothing is exposed to the internet: access via **Tailscale**. Moving from PC → VPS = copy the Postgres database and relaunch. Config comes from `config/*.toml` + `FACTORY__*` variables (e.g. `FACTORY__DATABASE_URL`). For split/cloud topologies, rolling zero-downtime deployments, backups and tuning constants, see [docs/self-hosting.md](docs/self-hosting.md).

## Cross-compilation (macOS → Linux/Windows)

```bash
rustup target add x86_64-unknown-linux-gnu
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc -p api
```
