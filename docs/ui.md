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

## Layout

`AppLayout` owns the sidebar and the main element. The main renders route shells
directly: `AppShell` composes one header and one content area, and the channel and
thread each own one. Their `Resizable` handle spans the full available height and
supports pointer and keyboard resizing. Other routes use `DefaultAppShell` for the
standard app chrome. `SessionPanel` keeps its existing static separator until the
session layout is designed.

## Design tokens

Declared once in `src/renderer/index.css`; components never restate the value.

| Token | Value | Used by |
| --- | --- | --- |
| `--ui-sidebar-radius` | `var(--radius-md)` = 10 px | sidebar rows only |
| `rounded-md` / `--radius-md` | `var(--ui-radius)` = 10 px | popup items and inline badges |
| `rounded-lg` / `--radius-lg` | `calc(var(--ui-radius) + 4 px)` = 14 px | inputs, textareas, OTP slots, token editor, menu/popover/select panels |
| `rounded-xl` / `--radius-xl` | `calc(var(--ui-radius) + 8 px)` = 18 px | cards, dialogs and the composer |
| `rounded-full` / `--radius-full` | 9999 px | buttons, tabs, visual triggers, segmented control, avatars and status dots |
| `h-(--button-h-sm)` | 26 px | `sm` text and icon buttons |
| `h-(--button-h-md)` | 34 px | `md` text and icon buttons, menu and popover items |
| `h-(--control-h-xs)` | 24 px | avatars |
| `h-(--control-h-sm)` | 28 px | small inputs, sidebar rows |
| `h-(--control-h-md)` | 32 px | inputs, tabs |
| `h-(--control-h-xl)` | 44 px | OTP slots, composer textarea minimum |
| `--inset-sm` / `md` / `lg` / `xl` | 4 / 8 / 24 / 16 px | popover panel / app chrome / pages / composer |
| `--font-size` | `calc(var(--ui-font-size) - 3 px)` = 11 px | avatar initials, small labels and tool details |

Radius follows the component role rather than its height. Buttons, tabs and visual
triggers use `rounded-full`; popup items and inline badges use `rounded-md`; inputs and
floating panels use `rounded-lg`; cards, dialogs and the composer use `rounded-xl`.
Sidebar rows are the only consumers of `--ui-sidebar-radius`, currently an alias for
`--radius-md`. The composer keeps its card radius while its token editor uses the input
radius. Embedded listboxes use their `bare` variant inside popovers so only the popover
paints a surface.

Text buttons have fixed heights and more horizontal than vertical padding: `sm` is 26 px
high with `px-2 py-0.5`, and `md` is 34 px high with `px-3 py-1.5` and is the default.
Both use `rounded-full`. Use `sm` for compact text controls nested inside another control
or row, and `md` for standalone actions. `size="icon-sm"` and `size="icon-md"` render
26/34 px squares with the same full radius and preserve the chosen color variant; use them
for icon-only actions. Inputs and tabs take a control height token instead, so a form
keeps a predictable row height.

Sidebar tree wrappers in `components/sidebar/tree.tsx` own the row presentation.
`SidebarNavigation` renders one `SidebarTree`: a static Logs/Agents `SidebarTreeSection`, an
optional orphan-channel section, then one `SidebarCategory` branch per category. Navigation,
category and channel labels share `h-(--control-h-sm)` (28 px), `rounded-(--ui-sidebar-radius)`
and 8 px horizontal padding. Categories use `text-xs` and navigation/channel labels use `text-sm`,
without changing the fixed row height. Categories use normal-weight sidebar-foreground text at rest
and primary text on hover; channels use muted-foreground text at rest and primary text on hover and
current states. Rows use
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
| `--ui-sidebar-item-background-hover` | hover surface of sidebar tree rows and popover triggers |
| `--ui-muted` / `--ui-muted-foreground` | hover and selected fills, hints and secondary text |
| `--ui-border` | dividers, popup edges and the base border color |
| `--ui-input` | default borders of inputs, selects, checkboxes and buttons; aliases `--ui-border` |
| `--ui-primary` / `--ui-primary-foreground` | active and content text, checked and filled states, and their text |
| `--ui-control-background` | default surface of neutral buttons, inputs, selects, popovers, tabs and textareas |
| `--ui-control-background-hover` | hover surface of neutral controls |
| `--ui-control-background-active` | active, pressed and focused surface of neutral controls |
| `--ui-control-foreground` | base text of neutral controls and field labels |
| `--ui-control-border-active` | hover, active and focused control borders |
| `--ui-destructive` | errors and invalid borders |
| `--ui-ring` / `--ui-ring-border` | focus outline and focused field border |
| `--ui-overlay` / `--ui-shadow` | modal backdrop and popup shadows |
| `--ui-shadow-left` | directional shadow cast left by the thread separator |

The app-level control and sidebar-row tokens are semantic extensions: ui-sdk has no separate
tokens for surfaces that differ from the page or sidebar surface. The light palette keeps `#ffffff`
for the page and `#f7f7f9` for the sidebar, with `#f1f1f4` for neutral controls, `#e4e4e9` for
control and sidebar hover backgrounds, `#d4d4dc` for active/muted fills and borders.
Input borders alias the classic border token in both color schemes. The dark palette uses `#151516`
for the page, `#08090a` for the sidebar, `#222222` for neutral controls, muted fills and current
sidebar rows, `#2f2f2e` for control hover backgrounds, `#3c3c3a` for control active/focused
backgrounds, `#151616` for sidebar row hover backgrounds, `#2c2c2c` for borders, `#5f5f5f` for
active borders, `#acacac` for secondary UI text, `#e8e8e9` for foreground and `#f7f8f8` for primary/content text. Solid, ghost
and destructive button variants keep their semantics; bare inputs and textareas stay transparent.

Iterate the theme by overriding these `--ui-*` color tokens on `:root` in `index.css`.
The same block keeps the app's non-color foundations: `--ui-spacing`,
`--ui-radius`, `--ui-sidebar-radius`, `--ui-font-size`, `--ui-line-height`, `--ui-font-sans` and
`--ui-font-mono`.
The body uses `--ui-background` and `--ui-foreground`; the base layer maps border color to
`--ui-border`. The sidebar applies its surface and foreground directly in its component instead
of remapping `--ui-background` or `--ui-foreground`, so dialogs and other overlays keep the root
page tokens. Active sidebar rows use `--ui-primary` explicitly. Sidebar popover triggers
use the sidebar surface at rest, sidebar-item-background-hover on hover and muted when active.
Their portalled content explicitly applies `--ui-sidebar-background`. Popover active fills follow
`data-open`, not focus, so returning focus to the trigger after dismissal leaves no active fill.
Ui-sdk parts consume the same
tokens for colors, focus and shadows. Component overrides cover the sidebar presentation, neutral
control surfaces and states, ghost buttons, field labels, select content and rounded tabs;
they reuse theme tokens instead of introducing another color scale.

Custom elements outside the ui-sdk catalog reference the same theme tokens directly,
for example `bg-(--ui-muted)`, `bg-(--ui-primary)` or `shadow-(--ui-shadow)`. They do not
introduce another color scale.
