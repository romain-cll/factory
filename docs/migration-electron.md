# Migration plan: GPUI desktop → Electron

Status: in progress. The backend (`crates/api`, `crates/shared`) is **not touched** by this
migration. The API contract (`{"error": {"code", "detail"}}`), the stable error codes
(`shared::error::codes`, dot-notation), multi-tenancy, and all Rust business-logic
tests stay exactly as they are.

## Progress

- **Phase 0 — done.** `hooks/commit-msg` now validates via the grep in
  `hooks/lib/lint-commit-msg.sh` (fixture-tested by `hooks/test-lint-commit-msg.sh`,
  run in CI). `conventional_commit.rs` removed from xtask. `hooks/pre-push` runs
  `cargo xtask check` + `pnpm lint` (when `apps/desktop` exists). xtask file collectors
  now exclude `node_modules`/`out`/`dist`.
- **Phase 1 — done.** `apps/desktop` scaffolded (electron-vite, pnpm workspace at root).
  Bindings are generated with **ts-rs** (not specta): `#[derive(TS)]` on the public types
  of `crates/shared`, exported by `crates/shared/tests/ts_bindings.rs` only when
  `TS_RS_EXPORT_DIR` is set (`pnpm gen:bindings`), plus a generated `error-codes.ts`
  (`ERROR_CODES` + `ErrorCode`) used to type the i18n `errors.*` keys. Bindings are
  gitignored and regenerated in CI. shadcn initialized with preset `bJysdLb3g`
  (style `base-nova`, neutral base; colors deferred). Login screen + `apiClient` +
  `wsClient` + typed i18next are in place. CI has a `desktop` job (bindings +
  typecheck + lint). Verified: `cargo xtask check` OK, `pnpm typecheck`/`lint`/`build` OK.
- **Phase 2 — done.** All screens ported: home (stats), channels (sidebar tree,
  channel view with messages + reply/thread_root_id, channel creation), agents
  (create, run with key + input, answer, runs list), keys (list/create/delete secrets
  with provider picker), model (manual call). Session restore via `safeStorage`
  (refresh token), WS singleton with subscription restore wired in the shell layout.
- **Phase 3 — done.** `crates/desktop` and `crates/app-design` deleted, `gpui-kit`
  removed from the workspace, GPUI-specific xtask linters (`ui_isolation`,
  `ui_component_reuse`, `ui_strings`) removed — their invariants now live in the ESLint
  custom rules (`local/no-comments`, `local/english-only`, `local/ui-strings`).
  `XTASK_SKIP_DESKTOP` gone from CI/xtask. AGENTS.md / README / `docs/ui.md` /
  `docs/priorisation.md` updated.

## Locked stack decisions

- App lives in a new top-level `apps/desktop/` (pnpm package), alongside
  `crates/desktop` (GPUI) until the migration completes, then `crates/desktop` is deleted.
- Electron + electron-vite, pnpm, React 19 + TypeScript.
- TanStack Router (file-based) + TanStack Query v5 for server state; Zustand for UI state.
- shadcn/ui + Radix + Tailwind, initialized with `--preset bJysdLb3g`. Spacing, radius,
  sizing and all non-color tokens come from that preset — the current GPUI theme is NOT
  carried over. Colors are intentionally deferred: the preset's palette is used for now
  and will be reviewed later.
  Convention: shadcn component before hand-rolled UI (replaces the gpui-kit catalog rule).
- HTTP: typed `apiClient` on `fetch`, parses the error envelope, proactive JWT refresh
  (port of `crates/desktop/src/api.rs`).
- WebSocket: native `WebSocket` + thin typed wrapper with retry/backoff and
  subscription restore (port of `crates/desktop/src/ws.rs`). Raw JSON protocol,
  `/api/v1/ws?token=...`, `WsEvent`/`WsCommand`.
- Types: specta (`#[derive(TS)]` in `crates/shared`) generates TS bindings consumed by
  the renderer, including the exported error-code list.
- i18n: i18next, fully typed (`CustomTypeOptions.resources = typeof en`).
  Layout: `text/<BCP-47>/<domain>.ts` (e.g. `text/fr-FR/login.ts`), reference locale `en`.
  Error codes map 1:1 to keys (`t("errors." + code)`), and the `errors` subtree is typed
  against the specta-exported code list so a missing translation is a compile error.
  Language switch at runtime via `i18n.changeLanguage`.
- Secrets (BYOK API keys): Electron `safeStorage` in the main process via IPC.
- Lint split: `cargo xtask check` lints Rust only; the desktop TS app has its own ESLint
  flat config (`pnpm lint`) with typescript-eslint plus local custom rules porting the
  structural invariants: no comments, English-only strings, no user-facing string
  literals with spaces in screens, no raw error `detail` interpolation in screens.
- Tests: no UI tests. Business logic tests stay in Rust (`cargo nextest run -p shared -p api -p xtask`).

## Phase 0 — repo / lint changes

1. `hooks/commit-msg`: replace the `cargo run -p xtask -- lint-commit "$1"` call with a
   plain `grep -E` validation of `type(scope): description`. The check stays
   deterministic; add a small fixture-based test (valid/invalid messages) so it stays
   tested without Rust.
2. Remove `crates/xtask/src/conventional_commit.rs`, its wiring in `main.rs`, and its
   tests. `cargo xtask check` keeps linting Rust only (`no_comments`, `english_only` on
   non-TS files, `module_isolation`, `provider_isolation`, `ui_isolation`).
3. `hooks/pre-push` runs `cargo xtask check` (Rust) and `pnpm lint` (desktop TS) when
   `apps/desktop` exists.
4. CI (`.github/workflows/ci.yml`): the `commit-msg` fixture test
   (`hooks/test-lint-commit-msg.sh`) runs next to the Rust job. The desktop job
   (pnpm install + typecheck + lint) is added in Phase 1 once `apps/desktop` exists.

## Phase 1 — scaffold `apps/desktop`

1. electron-vite project: main / preload / renderer split, pnpm workspace at the repo root.
2. Renderer deps: React 19, TS, TanStack Router, TanStack Query, Zustand, i18next +
   react-i18next, Tailwind, shadcn/ui (Radix).
3. specta export step: a cargo command (or build script) generating
   `apps/desktop/src/bindings/` from `crates/shared` (types + error codes).
4. `apiClient` + auth flow (login screen first) validated end-to-end against the real
   local API (`cargo run -p api`).
5. `wsClient` wrapper (retry/backoff, subscription restore) + a dev harness page.
6. ESLint flat config with the custom structural rules; i18n typed setup with `en` +
   one second locale to prove the typing.

Acceptance: `pnpm typecheck`, `pnpm lint`, login works against the local API over HTTP
and WS.

## Phase 2 — screen-by-screen migration

Order (each step: port the screen, port its strings to `text/<locale>/<domain>.ts`,
verify against the real API, visual check of the screen):

1. login (with Phase 1)
2. home
3. channels (threads)
4. agents / runs
5. keys (safeStorage via IPC)
6. model / chat

Acceptance per screen: typecheck + lint pass, screen works against the local API,
visual verification done (mandatory after any screen change).

## Phase 3 — parity and cleanup

1. Full manual pass over every screen vs. the old GPUI client (parity checklist).
2. Delete `crates/desktop` and its GPUI dependency; remove the desktop crate from the
   workspace and CI.
3. Point xtask UI linters exclusively at Rust (or remove UI-specific ones that no longer
   apply); update `AGENTS.md` and `docs/ui.md` references to GPUI.
4. Update `hooks/pre-push` to drop the GPUI build check.

## Invariants (never change during the migration)

- API wire format and error codes; `detail` never shown raw on screen (linter-enforced).
- English-only codebase and user-facing source strings (linter-enforced).
- No `//` comments, no `unwrap`-class panics in Rust; typed errors in TS via the envelope.
- No UI tests; business logic tests only in `shared` / `api` / `xtask`.
