//! App wrappers around gpui-kit components (rule R2): simple, typed API,
//! no gpui-kit type exposed to screens.

mod button;
mod icon;
mod input;
mod label;
mod otp_input;
mod select;
mod shell;

pub use button::{AppButton, AppButtonVariant};
pub use icon::{AppIcon, AppIconName};
pub use input::{AppInput, AppInputEvent};
pub use label::AppLabel;
pub use otp_input::{AppOtpEvent, AppOtpInput};
pub use select::{AppSelect, AppSelectState};
pub use shell::{AppNavItem, AppPage, AppShell, AppSidebar};
