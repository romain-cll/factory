//! Wrappers applicatifs des composants gpui-kit (règle R2) : API simple et typée,
//! aucun type de gpui-kit exposé aux écrans.

mod button;
mod input;
mod label;

pub use button::{AppButton, AppButtonVariant};
pub use input::{AppInput, AppInputEvent};
pub use label::AppLabel;
