//! Native application menu bar: the macOS app menu (first menu) with Quit.
//! Windows and Linux have no native menu bar: these definitions stay dormant there.

use gpui_kit::{actions, App, KeyBinding, Menu, MenuItem};

actions!(app_design, [Quit]);

/// Register the native application menus and the global Quit binding.
pub fn init_menus(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action::<Quit>(|_, cx| cx.quit());
    cx.set_menus([Menu::new("desktop").items([MenuItem::action("Quit desktop", Quit)])]);
}
