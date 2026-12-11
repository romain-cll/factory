# AGENTS.md — instructions for AI agents working on this repository

Project Factory: orchestrator of autonomous AI agents. Cargo monorepo: `crates/api` (Axum+Tokio+sqlx), `crates/shared` (types/errors), `crates/xtask` (tasks), plus the frontends in `apps/` (pnpm workspace root: `apps/desktop` Electron + React now, `apps/mobile` React Native later; UI rules in `docs/ui.md`). The repo root stays Rust + infra only: `Cargo.toml`, `crates/`, `migrations/`, `hooks/`, `docs/`.

Vocabulary: a **group** brings together **agents**, each agent runs **workflows** made of **steps**. Settings cascade: global → group → agent → workflow → step.

## Business model (structuring decisions, locked in from day one)

Open source Apache-2.0 (`LICENSE` at the root) + hybrid SaaS: monetization on hosting and governance, never on inference. Solo self-host free and complete (BYOK/BYOS). Hosted Teams paid. Enterprise deferred but architected.

Guiding rule: **everything structural is decided now, everything commercial is decided when customers ask for it.**

The 5 architecture points, in force from day 1:

1. Team/enterprise modules isolated in `crates/modules/teams` and `crates/modules/enterprise`, enabled by feature flags. No teams/enterprise code scattered in the core (enforced by the `xtask` linter): only the extension point `crates/api/src/modules/` may reference them.
2. Feature flags + license key: the mechanism exists from the start (schema `core`, table `licenses`, offline Ed25519 verification with embedded public key), but stays dormant until any license is issued. The signing private key never lives in the repo or the binary: offline, on the publisher's machine, used only by the internal license generation tool.
3. Native multi-tenancy: the workspace (`tenant_id`) is the first-class entity, present on every business row.
4. Decoupled secrets: encrypted in the database (`secrets`), master key outside the database, never in plaintext in a config file. Local in solo, centralized with rights and audit in teams.
5. Abstract auth: `IdentityProvider` trait (shared), replaceable — local first, OIDC/Entra later.

## Priority order (inverted pyramid)

When you fix or add something, invest in this order:

1. Architecture / API design in code (the code makes the error impossible)
2. Lint rules + types + tests (deterministic, replayed at every build)
3. Runtime verification (the agent runs the code)
4. Formal verification / property-based
5. Prose (this file) last — only for what requires judgment

## Hard rules (enforced by `cargo xtask check`, blocking)

- No `//` or `/* */` comments in code. `///` / `//!` docs allowed and expected on public code. A comment is never an excuse for bad code: rename, refactor.
- No `#[allow(...)]`. Fix the cause.
- No `unwrap` / `expect` / `panic!` / `todo!` / `unimplemented!` / `dbg!` outside tests (`#[cfg(test)]` and `tests/` are the only tolerated places).
- No `unsafe`.
- No `println!` / `eprintln!` in `api`, `shared` (use `tracing`) and no `console.log` in `apps/desktop` (ESLint-enforced).
- Typed errors with `thiserror` (`AppError` in `shared`). `anyhow` only at the entry point (`main`).
- All incoming data is validated: `serde` + `validator` before use.
- Business logic tests only, in `shared` and `api` (`cargo nextest run -p shared -p api`). Never UI tests: the desktop app (`apps/desktop`) is excluded from the test suite.
- English only: the whole codebase (code, comments, error messages, logs, docs) is in English — this is an open source project. Enforced by the `english_only` xtask linter on `.rs` / `.md` / `.sql` / `.toml` / `.yml` / `.yaml` / `.env.example` files, excluding `docs/reference/` and `target/`.
- The API exposes its OpenAPI contract at `GET /api/v1/openapi.json` (utoipa annotations in `crates/api`; anti-drift test in `routes.rs`). The desktop generates its typed client from it (`pnpm gen` in `apps/desktop`: ts-rs bindings for WS types + `openapi-typescript` for HTTP, both gitignored and regenerated in CI).
- API error wire format is `{"error": {"code": ..., "detail": ...}}`: `code` is a stable machine-readable identifier from `shared::error::ErrorCode` (an enum whose serde rename is the exact wire value; exported to TS and OpenAPI from the same source), the desktop maps it to an i18n key `errors.<code>`, `detail` is English, never contains a secret, and serves logs/tests/fallback.
- UI strings in desktop screens (`apps/desktop/src/renderer/screens/`) come only from the i18n layer (i18next, typed, files `src/renderer/text/<BCP-47>.ts`, default `en`). Enforced by the ESLint `local/ui-strings` rule (no string literal with a space + a word in screens).
- Screens never display raw error details: what the user sees comes only from `translateError(code)`; the raw `detail` goes to the logs. Enforced by the ESLint `local/ui-strings` rule (no `{e}` / `{err}` / `{error}` interpolation in screens). The API sends clean English details (`AppError::validation` maps validator errors to `invalid <field>`).

## Process: a detected problem becomes a written rule

When you see an agent (or a human) make a mistake:

1. Turn the correction into a deterministic check: a clippy rule, an `xtask` linter rule (`crates/xtask/src/no_comments.rs`), or a test.
2. Never add "don't do that" in prose in this file — it is not executable.
3. Also clean up existing code that violates the rule (agents copy established patterns: the codebase is a garden, zero anti-patterns, zero workarounds, zero leftover technical debt).

## Prioritization (how we build, locked order in docs/priorisation.md)

1. We only create a table/block when its content is ~90% stable: migrations are additive, what locks us in is renames and FKs placed early toward fuzzy concepts. We create the stable, we defer the fuzzy.
2. The data model (`docs/data-model.md`) is the map of everything: no table exists outside the data model without being documented there first, each table keeps its status (`done` / `beta` / `after beta` / `later`).
3. We serve the goal, not the data model: milestone 1 = a logged model call with its cost, milestone 2 = an agent that runs on its own.

## Git: trunk-based, protected `main`

Never push directly to `main` (GitHub protection: PR required, CI `check` required and up to date, force-push forbidden, linear history).

Workflow: branch `feat/xxx` (or `fix/`, `ci/`) → push (the `pre-push` hook runs `cargo xtask check`, see below) → `gh pr create --base main --head <branch>` → wait for the green CI check → `gh pr merge --squash --delete-branch` → `git checkout main && git pull --rebase origin main`.

Git hooks versioned in `hooks/`, activated by `.envrc` (`git config core.hooksPath`): `commit-msg` enforces Conventional Commits (`type(scope): description`, validated by the grep in `hooks/lib/lint-commit-msg.sh`, fixture-tested by `hooks/test-lint-commit-msg.sh` in CI), `pre-push` runs `cargo xtask check` (plus `pnpm lint` in `apps/desktop` when it exists). `core.hooksPath` is a per-clone setting: without `.envrc`/direnv, remember `git config core.hooksPath \"$PWD/hooks\"` after a clone.

## Commands

```bash
cargo xtask check        # run automatically by the pre-push hook: fmt + clippy -D warnings + no-comments + module-isolation + nextest
cargo nextest run -p shared -p api -p xtask   # business logic tests + xtask linter tests
cargo run -p api         # API on http://127.0.0.1:8080 (Postgres on 127.0.0.1:5434, see .env)
cd apps/desktop && pnpm dev   # Electron client
```

- pnpm 10 blocks dependency build scripts by default; `electron` and `esbuild` are allowlisted via `onlyBuiltDependencies` in `apps/pnpm-workspace.yaml`, so fresh installs download the Electron binary automatically. On an existing install after pulling that change: `cd apps && pnpm --filter desktop rebuild electron`.
- TS bindings (`apps/desktop/src/renderer/bindings/`, gitignored) are regenerated automatically before `dev`/`build`/`typecheck` (`pre*` scripts run `pnpm gen:bindings`). To see the renderer console in the terminal: `ELECTRON_ENABLE_LOGGING=1 pnpm dev`.

- Migrations are immutable once applied: sqlx stores a SHA-384 checksum of each migration file in `_sqlx_migrations` and refuses to start if a file changed. Never edit an existing migration (not even a comment): always add a new one, and write its SQL comments in English from the start.
- Dev database: `docker compose up -d postgres` (variables come from `.env` at the root, git-ignored), then `sqlx database create && sqlx migrate run`. `.env` is exported automatically into the shell by **direnv** (`.envrc` committed, `brew install direnv`, zsh hook, `direnv allow` at the root) — no manual export. Compilation without a database: `SQLX_OFFLINE=true` (queries pre-verified in `.sqlx/`).
