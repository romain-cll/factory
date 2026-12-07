//! UI text layer (i18n).
//!
//! One module per language, named by its BCP 47 tag (`en`, later `fr`, `en_gb`…);
//! a region variant falls back to its root language. The active language is English
//! for now (`pub use en::*`). Screens never hardcode display strings: they call
//! `text::*` (enforced by the xtask `ui_strings` linter on `src/screens/`).

pub mod en;

pub use en::*;
