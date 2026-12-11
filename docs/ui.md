# UI — desktop design rules (Electron + shadcn)

The desktop app lives in `apps/desktop` (Electron + electron-vite, React 19, pnpm).
Migration history: see the dated entries in `docs/priorisation.md`.

Stack: TanStack Router + TanStack Query (server state), Zustand (UI state),
i18next (typed keys), shadcn/ui preset `bJysdLb3g` (style `base-nova`, neutral base).
Spacing / radius / sizing tokens come from the preset CSS (`src/renderer/index.css`);
colors are provisional (neutral palette) and will be reworked separately.

## Rules

**R1 — Component catalog first.** Before any hand-rolled UI, check the installed
shadcn components (`apps/desktop/src/renderer/components/ui/`) and add missing ones
with `npx shadcn@latest add <name>`. No bespoke component when a catalog one fits.

**R2 — i18n only in screens.** User-facing strings in
`src/renderer/screens/` come exclusively from `t('...')` keys
(`src/renderer/text/<BCP-47>.ts`, reference locale `en`). Enforced by ESLint
`local/ui-strings`.

**R3 — Never raw error details.** Screens show only `translateError(code)`; the API
`detail` stays in the logs. Enforced by ESLint `local/ui-strings` (no `{e}`/`{err}`/
`{error}` interpolation in screens).

**R4 — English-only source.** All source strings are English; translations live in
`text/<locale>.ts` (BCP 47). Enforced by ESLint `local/english-only` (French-specific
characters) outside `text/`, plus `local/no-comments` (no comments in TS).

**R5 — Typed contracts.** API types and error codes are generated from
`crates/shared` via ts-rs (`pnpm gen:bindings` in `apps/desktop`, gitignored, regenerated
in CI). Never hand-write a type that exists in `shared`.

**R6 — Secrets stay in the main process.** Provider keys / tokens are stored encrypted
via Electron `safeStorage` (IPC `secrets:*`), never in the renderer or localStorage.

**R7 — Process per screen.** Before building a screen: primary task, object viewed or
edited, actions, decision info, and the empty / loading / error states.

**R8 — Visual verification (mandatory after any screen change).** A screen change in
`src/renderer/screens/` is not done until the app has been run (`pnpm dev`), the affected
screen opened, and visually verified with a screenshot and the accessibility tree: layout,
focus ring, overlay open/close states, empty and loading states. The verified items must
be reported in the final message.
