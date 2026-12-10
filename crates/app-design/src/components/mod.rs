//! App wrappers around gpui-kit components (rule R2): simple, typed API,
//! no gpui-kit type exposed to screens.

mod button;
mod icon;
mod input;
mod label;
mod menu;
mod otp_input;
mod select;
mod shell;
mod sidebar;

pub use button::{AppButton, AppButtonVariant};
pub use icon::{AppIcon, AppIconName};
pub use input::{AppInput, AppInputEvent};
pub use label::AppLabel;
pub use menu::AppMenu;
pub use otp_input::{AppOtpEvent, AppOtpInput};
pub use select::{AppSelect, AppSelectState};
pub use shell::{AppPage, AppShell};
pub use sidebar::{
    sidebar_icon, AppSidebar, AppSidebarGroup, AppSidebarHeader, AppSidebarMenu,
    AppSidebarMenuItem, AppSidebarToggle,
};
