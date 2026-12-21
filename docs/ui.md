# UI — desktop design rules (Electron + Base UI)

The desktop app lives in `apps/desktop` (Electron + electron-vite, React 19, pnpm).
Migration history: see the dated entries in `docs/priorisation.md`.

Stack: TanStack Router + TanStack Query (server state), Zustand (UI state),
i18next (typed keys), ui-sdk (`@ui-sdk/react`) behaviors with styled components
vendored in `src/renderer/components/ui/`.
Spacing / radius / sizing tokens come from the theme CSS (`src/renderer/index.css`,
see Design tokens below). Colors come from `@ui-sdk/core/web.css` and its `--ui-*`
tokens: no component states a palette of its own.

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

**R9 — Theme colors only.** Colors come from the ui-sdk `--ui-*` tokens. A class list
never uses a palette color (`text-neutral-400`, `bg-white`, `border-red-500`), a raw literal
(`bg-[#fff]`) or a retired semantic token (`text-foreground`, `bg-surface`, `border-line`).
Custom elements may reference the default tokens directly (`bg-(--ui-muted)`,
`text-(--ui-muted-foreground)`). Theme iterations override `--ui-*` once in `index.css`.
Enforced by ESLint `local/color-tokens` everywhere in `src/renderer/`, vendored components
included.

## Design tokens

Declared once in `src/renderer/index.css`; components never restate the value.

| Token | Value | Used by |
| --- | --- | --- |
| `rounded-xs` | 6 px | `sm` text and icon buttons |
| `rounded-sm` | `calc(var(--ui-radius) - 2 px)` = 8 px | `sm` inputs, inline tokens, sidebar rows |
| `rounded-md` | `calc(var(--ui-radius))` = 10 px | `md` controls and compact surfaces: buttons, inputs, tabs, cards, popover triggers, OTP slots |
| `rounded-lg` | `calc(var(--ui-radius) + 4 px)` = 14 px | popover, menu and select panels |
| `rounded-xl` | `calc(var(--ui-radius) + 8 px)` = 18 px | dialogs, the composer card |
| `h-(--button-h-sm)` | 26 px | `sm` text and icon buttons |
| `h-(--button-h-md)` | 34 px | `md` text and icon buttons, menu and popover items |
| `h-(--control-h-xs)` | 24 px | avatars |
| `h-(--control-h-sm)` | 28 px | small inputs, sidebar rows |
| `h-(--control-h-md)` | 32 px | inputs, tabs |
| `h-(--control-h-xl)` | 44 px | OTP slots, composer textarea minimum |
| `--inset-sm` / `md` / `lg` / `xl` | 4 / 8 / 24 / 16 px | popover panel / app chrome / pages / composer |
| `--font-size` | `calc(var(--ui-font-size) - 3 px)` = 11 px | avatar initials, small labels and tool details |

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
them for icon-only actions. Inputs and tabs take a control height token instead, so a form
keeps a predictable row height.

Sidebar tree wrappers in `components/sidebar/tree.tsx` own the row presentation.
`SidebarNavigation` renders one `SidebarTree`: a static Logs/Agents `SidebarTreeSection`, an
optional orphan-channel section, then one `SidebarCategory` branch per category. Navigation,
category and channel labels share `h-(--control-h-sm)` (28 px), `rounded-sm` and 8 px horizontal
padding. Categories use medium sidebar-foreground text at rest and primary text on hover;
channels use muted-foreground text at rest and primary text on hover and current states. Rows use
sidebar-item-background-hover on hover and muted on current, with current taking precedence. The
root tree's `gap-(--inset-xl)` (16 px) separates its direct
children. Sections and category groups use `gap-0`, and items have no margin, so rows inside a
section or branch stay contiguous. Channel rows omit `children`, so only categories are branches.
`ui/tree` keeps only the structure and group animation, without a default gap.

Enforced by ESLint `local/design-tokens`: a file that authors control geometry
(`src/renderer/components/ui/`) may write numeric padding, because its size matrices are
the only place padding is decided, but not numeric heights or radii; every other file may
write neither padding nor radius and composes those components instead. Only `0`, `px`,
fluid sizes (`full`, `auto`, `screen`) and arbitrary `(...)` or `[...]` values are exempt.

## Color tokens

Colors override the ui-sdk defaults with a Linear-inspired palette.
`src/renderer/index.css` imports `@ui-sdk/core/layer.css`, then Tailwind, then
`@ui-sdk/core/web.css` in the `components` layer. The default declarations stay in `web.css`
and are not duplicated: `index.css` contains only the overrides and the app foundations.
No custom `--color-*` mapping is used.

The renderer stores the theme preference (`system`, `light` or `dark`) in localStorage under
`factory-theme-preference`. `index.html` applies it before the bundle to avoid a flash, and
`lib/theme.ts` owns updates and cross-window storage events. The matching
`:root[data-theme=...]` rules set `color-scheme`, so `light-dark()` resolves every token.

`web.css` declares the following tokens on `:root`, using `light-dark()` and following the
system color scheme:

| Token | Used by |
| --- | --- |
| `--ui-background` / `--ui-foreground` | page and popup surfaces, and their content text |
| `--ui-sidebar-background` / `--ui-sidebar-foreground` | sidebar surface and base text |
| `--ui-sidebar-item-background-hover` | hover surface of sidebar tree rows |
| `--ui-muted` / `--ui-muted-foreground` | hover and selected fills, hints and secondary text |
| `--ui-border` | dividers, popup edges and the base border color |
| `--ui-input` | default borders of inputs, selects, checkboxes and buttons |
| `--ui-primary` / `--ui-primary-foreground` | active and content text, checked and filled states, and their text |
| `--ui-control-background` | default surface of neutral buttons, inputs, selects, tabs and textareas |
| `--ui-control-background-hover` | hover surface of neutral controls |
| `--ui-control-background-active` | active, pressed and focused surface of neutral controls |
| `--ui-control-foreground` | base text of neutral controls and field labels |
| `--ui-control-border-active` | hover, active and focused control borders |
| `--ui-destructive` | errors and invalid borders |
| `--ui-ring` / `--ui-ring-border` | focus outline and focused field border |
| `--ui-overlay` / `--ui-shadow` | modal backdrop and popup shadows |

The app-level control and sidebar-row tokens are semantic extensions: ui-sdk has no separate
tokens for surfaces that differ from the page or sidebar surface. The dark palette uses `#151516`
for the page, `#08090a` for the sidebar, `#222222` for neutral controls, muted fills and current
sidebar rows, `#2f2f2e` for control hover backgrounds, `#3c3c3a` for control active/focused
backgrounds, `#151616` for sidebar row hover backgrounds, `#2c2c2c` for borders, `#5f5f5f` for
active borders, `#acacac` for base UI text and `#f7f8f8` for primary/content text. Solid, ghost
and destructive button variants keep their semantics; bare inputs and textareas stay transparent.

Iterate the theme by overriding these `--ui-*` color tokens on `:root` in `index.css`.
The same block keeps the app's non-color foundations: `--ui-spacing`,
`--ui-radius`, `--ui-font-size`, `--ui-line-height`, `--ui-font-sans` and `--ui-font-mono`.
The body uses `--ui-background` and `--ui-foreground`; the base layer maps border color to
`--ui-border`. On `[data-slot='sidebar']`, those two tokens are mapped to the sidebar tokens,
so base children use the sidebar surface and text while portalled popovers keep the page
surface. Active sidebar rows use `--ui-primary` explicitly. Ui-sdk parts consume the same
tokens for colors, focus and shadows. Component overrides cover the sidebar mapping, neutral
control surfaces and states, ghost buttons, field labels, select content and rounded tabs;
they reuse theme tokens instead of introducing another color scale.

Custom elements outside the ui-sdk catalog reference the same theme tokens directly,
for example `bg-(--ui-muted)`, `bg-(--ui-primary)` or `shadow-(--ui-shadow)`. They do not
introduce another color scale.
