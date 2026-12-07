//! App wrappers around gpui-kit components (rule R2): simple, typed API,
//! no gpui-kit type exposed to screens.

mod button;
mod input;
mod label;

pub use button::{AppButton, AppButtonVariant};
pub use input::{AppInput, AppInputEvent};
pub use label::AppLabel;
