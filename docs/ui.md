# UI — desktop design rules (Electron + Base UI)

The desktop app lives in `apps/desktop` (Electron + electron-vite, React 19, pnpm).
Migration history: see the dated entries in `docs/priorisation.md`.

Stack: TanStack Router + TanStack Query (server state), Zustand (UI state),
i18next (typed keys), ui-sdk (`@ui-sdk/react`) behaviors with styled components
vendored in `src/renderer/components/ui/`.
Spacing / radius / sizing tokens come from the theme CSS (`src/renderer/index.css`,
see Design tokens below), as do the colors: no component states one of its own.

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

**R9 — Theme colors only.** A class list names a theme token (`bg-primary`,
`text-muted-foreground`, `border-border`), never a palette color (`text-neutral-400`,
`bg-white`, `border-red-500`) and never a raw literal (`bg-[#fff]`). An opacity modifier on
a token is expected (`bg-foreground/10`, `ring-ring/40`). Enforced by ESLint
`local/color-tokens` everywhere in `src/renderer/`, vendored components included.

## Design tokens

Declared once in `src/renderer/index.css`; components never restate the value.

| Token | Value | Used by |
| --- | --- | --- |
| `rounded-xs` | 6 px | `sm` text and icon buttons, `sm` tree rows |
| `rounded-sm` | 8 px | `sm` inputs, inline tokens |
| `rounded-md` | 10 px | `md` controls and compact surfaces: buttons, inputs, tabs, tree rows, cards, popover triggers, OTP slots |
| `rounded-lg` | 14 px | popover, menu and select panels |
| `rounded-xl` | 18 px | dialogs, the composer card |
| `h-(--button-h-sm)` | 26 px | `sm` text and icon buttons, `sm` tree rows |
| `h-(--button-h-md)` | 34 px | `md` text and icon buttons, `md` tree rows, menu and popover items |
| `h-(--control-h-xs)` | 24 px | avatars |
| `h-(--control-h-sm)` | 28 px | small inputs |
| `h-(--control-h-md)` | 32 px | inputs, tabs |
| `h-(--control-h-xl)` | 44 px | OTP slots, composer textarea minimum |
| `--inset-sm` / `md` / `lg` / `xl` | 4 / 8 / 24 / 16 px | popover panel / app chrome / pages / composer |
| `text-2xs` | 11 px | avatar initials |

Radius follows the control height, never its role: a control and the surface that
contains it never disagree. A control nested in a padded surface takes the radius that
keeps the curves concentric (inner = outer − inset, so a `md` item inside a `lg` panel
with a 4 px inset). The composer card is the one exception: it keeps `rounded-xl`
whatever it contains, because it is a large input surface rather than a control.

Text buttons have fixed heights and more horizontal than vertical padding: `sm` is 26 px
high with `px-2 py-0.5` and `rounded-xs`, and `md` is 34 px high with `px-3 py-1.5` and
`rounded-md` and is the default. Use `sm` for compact text controls nested inside another
control or row, and `md` for standalone actions. `size="icon-sm"` and `size="icon-md"`
render 26/34 px squares with the matching radius and preserve the chosen color variant; use
them for icon-only actions. Tree labels use the same 26/34 px heights, so an `icon-sm`
button nested in a `md` row keeps a 4 px vertical and trailing inset. Inputs and tabs take
a control height token instead, so a form keeps a predictable row height.

Enforced by ESLint `local/design-tokens`: a file that authors control geometry
(`src/renderer/components/ui/`) may write numeric padding, because its size matrices are
the only place padding is decided, but not numeric heights or radii; every other file may
write neither padding nor radius and composes those components instead. Only `0`, `px`,
fluid sizes (`full`, `auto`, `screen`) and arbitrary `(...)` or `[...]` values are exempt.

## Color tokens

Declared in the same file, on the same principle: the raw values live in `:root` and are
mapped to Tailwind utilities in the `@theme inline` block, so a dark theme becomes one
block of overrides instead of a sweep through the components.

| Token | Value | Used by |
| --- | --- | --- |
| `background` | white | the content surface |
| `foreground` | neutral-900 | default ink, titles, and the ink of every tint |
| `muted-foreground` | neutral-600 | secondary text: message bodies, row labels, tabs |
| `faint-foreground` | neutral-500 | tertiary text: category labels, timestamps, placeholders |
| `popover` / `popover-foreground` | white / foreground | floating surfaces: popover, dialog, composer card |
| `muted` | neutral-100 | skeleton blocks |
| `border` | neutral-200 | dividers, separators, panel edges |
| `input` | neutral-300 | control edges: inputs, OTP slots |
| `ring` | neutral-400 | focus ring, consumed at `/40` |
| `scrim` | black | dialog backdrop, consumed at `/25` |
| `primary` / `primary-foreground` | neutral-900 / neutral-50 | avatar, outline button border, filled button ink |
| `button-primary-background` (+ `-hover`), `button-primary-shadow` | vertical neutral gradient / inset outline and outer shadow | filled button through `bg-button-primary`, `hover:bg-button-primary-hover` and `shadow-button-primary` |
| `secondary`, `accent` (+ `-foreground`) | neutral-100 / neutral-900 | reserved for a filled secondary control and a filled highlight |
| `destructive` (+ `-foreground`) | red-600 | field errors, invalid input state |
| `success` (+ `-foreground`) | green-500 | valid input state |

The sidebar repeats those names behind a `sidebar` prefix: `sidebar`, `sidebar-foreground`,
`sidebar-muted-foreground`, `sidebar-faint-foreground`, `sidebar-primary`,
`sidebar-primary-foreground`, `sidebar-border`, `sidebar-ring`. The
`<aside data-slot="sidebar">` re-points the unprefixed variables to them, so a component
dropped in the sidebar picks up the sidebar palette with no prop and no second class
matrix, and a panel portalled out of the sidebar falls back to the content palette.

Two shades collapse into one token: neutral 400 to 700 is three levels here (500, 600,
900), which is what a text ramp needs (tertiary, secondary, foreground) and what the 4.5:1
contrast minimum allows.

Tints stay alpha on the ink (`hover:bg-foreground/10`, `data-[current]:bg-foreground/15`,
`hover:bg-primary/80`), never a filled `muted` or `accent`, so a control keeps its hover
visible on any surface and stacking two of them never hides the second.
