# AGENTS.md — desktop crate

## UI component reuse (read before writing any interactive UI in `src/screens/`)

Before writing any interactive component in `src/screens/` — anything with
open/close, hover, selection or overlay behavior — you must first browse the
gpui-kit component catalog (<https://gpui-kit.com/component/>, vendored under
`docs/reference/gpui-kit/`) and reuse the existing component through
`app_design` whenever it covers the need. Hand-rolling that behavior is only
allowed when no equivalent exists in the catalog, and the absence must be
verified by browsing the catalog, not assumed.

Do not enumerate a fixed list of components to remember here: the rule applies
to every component the catalog provides, present and future. If a screen needs
an interaction, the first reflex is "which catalog component does this", not
"how do I build this".

Before creating or reworking any screen, read the normative Design Guides at
`docs/reference/gpui-kit/website/docs/design-guides.md` (the
`gpui-kit-design-guides` skill is a verbatim copy of that file — skills are
not auto-loaded, the file path is) and review the finished screen against it
before considering it done.

Enforced by the `ui_component_reuse` xtask linter: a manual open/close boolean
state combined with mouse handlers inside `src/screens/` is rejected.

## Visual verification (mandatory after any screen change)

After modifying anything in `src/screens/`, you must run the app
(`cargo run -p desktop`), open the affected screen, and visually verify it
with a screenshot and the accessibility tree: layout, focus ring, overlay
open/close states, empty and loading states. Report what was visually
verified in the final message. A screen change without a visual check is not
done.
