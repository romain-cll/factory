# UI — design system rules (gpui-kit)

Source of truth for components and API: the `docs/reference/gpui-kit` submodule
(examples + official design/coding guides, to be read by agents before any UI task).

Stack: `gpui-kit = "=0.12.0"` (gpui-pre + gpui-component + gpui-core umbrella), exact
pinned version. A single crate touches it: `crates/app-design`.

## Rules

**R1 — Isolated import (xtask lint `ui_isolation`).** No `gpui_kit` / `gpui::` /
`gpui_component` / `gpui_base` / `gpui_pre` outside `crates/app-design`. Screens
only import `app_design`, which re-exports the allowed primitives (`div`, `Entity`,
`Context`, `Window`, `SharedString`, prelude…).

**R2 — Typed wrappers.** Every third-party component goes through a wrapper in `app-design`
(`AppButton`, `AppInput`, `AppLabel`…) with a simple, typed API for our domain.
No gpui-kit type exposed to screens (view wrappers included, not just elements).

**R3 — Theme locked in app-design.** Init (`gpui_kit::init`, `Root` per window via
`open_window`, palette, base font) and semantic tokens live in
`crates/app-design/src/theme.rs`. No raw gpui-kit style exposed to screens.

**R4 — Zero literals (xtask lint `ui_isolation`).** No `px(...)` / `rgb(...)` /
`rgba(...)` / `hsla(...)` outside `app-design`. Colors: `cx.theme()` by semantic
role. Sizes/spacing/typography: rem helpers (`gap_2()`, `p_4()`, `text_sm()`,
`w_96()`…). `px()` reserved for documented physical boundaries (1 px hairline, bitmap).

**R5 — Isolated bump (consequence of R1–R3, testable).** Upgrading the `gpui-kit`
version must only require changes in `crates/app-design` (verified by grep:
no reference outside that crate).

**R6 — Bootstrap.** `app_design::init_app(cx)` once in `Application::run`, before
any window; gpui-kit's `open_window` sets the `Root` of each window.

**R7 — gpui patterns.** `SharedString` for any text held across frames;
semantic stable `ElementId`s (never the displayed label, never a list index);
controlled components (value in, callback = intent, the owner updates then
`cx.notify()`); never `notify` in `render`.

**R8 — Organization.** Features (login, secrets, channels, agents…) are modules of
`crates/desktop` (`src/features/…`). We only split into a crate when a concrete benefit
appears (build, ownership, parallelism) — not by default.

**R9 — Process per screen.** Before drawing a screen: write the primary task, the
object being viewed/edited, the available actions, the decision info, the
empty / loading / error / offline states, and the keyboard path.

R1, R4 and R5 are enforced by `cargo xtask check` (linter `ui_isolation`); R2, R3, R6,
R7 are review rules; R8 and R9 are process rules.
