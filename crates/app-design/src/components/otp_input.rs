//! One-time code input: wrapper around gpui-kit `OtpInput` / `OtpState`.
//! The component owns the per-cell rendering, caret and focus ring; domain
//! events are re-emitted as [`AppOtpEvent`].

use gpui_kit::component::input::{OtpEvent, OtpInput, OtpState};
use gpui_kit::component::{Sizable, Size};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render,
    SharedString, Subscription, Window,
};

/// Events emitted by [`AppOtpInput`], to listen to via `cx.subscribe`.
pub enum AppOtpEvent {
    Change,
    Complete,
}

impl EventEmitter<AppOtpEvent> for AppOtpInput {}

pub struct AppOtpInput {
    state: Entity<OtpState>,
    groups: usize,
    _subscription: Subscription,
}

impl AppOtpInput {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, length: usize) -> Self {
        let state = cx.new(|cx| OtpState::new(length, window, cx));
        let subscription =
            cx.subscribe(&state, |_this, _state, event: &OtpEvent, cx| match event {
                OtpEvent::Change => cx.emit(AppOtpEvent::Change),
                OtpEvent::Complete => cx.emit(AppOtpEvent::Complete),
                OtpEvent::Focus | OtpEvent::Blur => {}
            });
        Self {
            state,
            groups: 1,
            _subscription: subscription,
        }
    }

    #[must_use]
    pub fn value(&self, cx: &App) -> SharedString {
        self.state.read(cx).value().clone()
    }

    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        self.state
            .update(cx, |state, cx| state.set_value("", window, cx));
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    #[must_use]
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

impl Render for AppOtpInput {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        OtpInput::new(&self.state)
            .groups(self.groups)
            .with_size(Size::Large)
            .into_any_element()
    }
}
