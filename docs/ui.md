# UI — desktop design rules (Electron + Base UI)

The desktop app lives in `apps/desktop` (Electron + electron-vite, React 19, pnpm).
Migration history: see the dated entries in `docs/priorisation.md`.

Stack: TanStack Router + TanStack Query (server state), Zustand (UI state),
i18next (typed keys), ui-sdk (`@ui-sdk/react`) behaviors with styled components
vendored in `src/renderer/components/ui/`.
Spacing / radius / sizing tokens come from the theme CSS (`src/renderer/index.css`,
see Design tokens below); colors are provisional (neutral palette) and will be
reworked separately.

## Rules

**R1 — Component catalog first.** Before any hand-rolled UI, check the vendored
components (`apps/desktop/src/renderer/components/ui/`) and build on Base UI
primitives. No bespoke component when a catalog one fits.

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

## Design tokens

Declared once in `src/renderer/index.css`; components never restate the value.

| Token | Value | Used by |
| --- | --- | --- |
| `rounded-sm` | 6 px | `xs` and `sm` controls: buttons, sidebar tree rows, avatars, dialog close |
| `rounded-md` | 8 px | `md` controls: buttons, inputs, tabs, list and popover items |
| `rounded-lg` | 10 px | surfaces that own their padding: popover triggers, skeletons, OTP slots |
| `rounded-xl` | 12 px | popover panels |
| `rounded-2xl` | 16 px | dialogs, the composer card |
| `h-(--control-h-xs)` | 24 px | avatars |
| `h-(--control-h-sm)` | 28 px | small inputs |
| `h-(--control-h-md)` | 32 px | inputs, tabs, popover items |
| `h-(--control-h-xl)` | 44 px | OTP slots, composer textarea minimum |
| `--inset-sm` / `md` / `lg` / `xl` | 4 / 8 / 24 / 16 px | popover panel / app chrome / pages / composer |
| `text-2xs` | 11 px | avatar initials |

Radius follows the control height, never its role: a control and the surface that
contains it never disagree. A control nested in a padded surface takes the radius that
keeps the curves concentric (inner = outer − inset, so a `md` item inside an `xl` panel
with a 4 px inset). The composer card is the one exception: it keeps `rounded-2xl`
whatever it contains, because it is a large input surface rather than a control.

A `Button` is sized by its padding (`sm` is `p-1`, `md` is `p-1.5` and the default), not
by a height, so the gap around a nested control is the same on all four sides the way a
tinted hover stacks on any surface: an icon button comes out square, a text button taller
than an icon button of the same size. Sidebar tree rows use the same two sizes, so a row
and the button nested in it share one inset. Inputs, tabs and popover items take a height
token instead, so a form keeps a predictable row height.

Enforced by ESLint `local/design-tokens`: a file that authors control geometry
(`src/renderer/components/ui/`) may write numeric padding, because its size matrices are
the only place padding is decided, but not numeric heights or radii; every other file may
write neither padding nor radius and composes those components instead. Only `0`, `px`,
fluid sizes (`full`, `auto`, `screen`) and arbitrary `(...)` or `[...]` values are exempt.
