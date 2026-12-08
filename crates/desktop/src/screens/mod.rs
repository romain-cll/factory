//! App screens (one per sidebar nav entry) + the login screen.
//! Every display string goes through `crate::text` (xtask `ui_strings` linter).

pub mod agents;
pub mod channels;
pub mod home;
pub mod keys;
pub mod login;
pub mod model;

use crate::app::RootView;
use app_design::{App, Context};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Home,
    Channels,
    Agents,
    Model,
    Keys,
}

pub(crate) fn spawn_home_loads(view: &mut RootView, cx: &mut Context<RootView>) {
    view.start_ws(cx);
    view.refresh_channels(cx);
    view.refresh_agents(cx);
    view.refresh_runs(cx);
    view.refresh_secrets(cx);
    view.refresh_providers(cx);
}

pub(crate) fn app(cx: &App) -> &app_design::FxTokens {
    app_design::tokens(cx)
}
