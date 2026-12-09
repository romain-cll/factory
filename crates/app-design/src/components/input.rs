//! App text field: wrapper around `Input` / `InputState` (gpui-kit) with native caret,
//! selection, IME and copy-paste. Domain events: [`AppInputEvent`].

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, IntoElement, Render, SharedString,
    Subscription, Window,
};

/// Events emitted by [`AppInput`], to listen to via `cx.subscribe`.
pub enum AppInputEvent {
    Change,
    Submit,
}

impl EventEmitter<AppInputEvent> for AppInput {}

pub struct AppInput {
    state: Entity<InputState>,
    masked: bool,
    borderless: bool,
    _subscription: Subscription,
}

impl AppInput {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        placeholder: impl Into<SharedString>,
        masked: bool,
    ) -> Self {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .masked(masked)
        });
        let subscription = cx.subscribe(
            &state,
            |_this, _state, event: &InputEvent, cx| match event {
                InputEvent::Change => cx.emit(AppInputEvent::Change),
                InputEvent::PressEnter { .. } => cx.emit(AppInputEvent::Submit),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        Self {
            state,
            masked,
            borderless: false,
            _subscription: subscription,
        }
    }

    /// Removes the input's own border and focus ring, so a wrapping container
    /// can draw a single outline around the whole composite (used for the OTP
    /// cells and the username field with its "@" prefix and availability badge).
    #[must_use]
    pub fn borderless(mut self) -> Self {
        self.borderless = true;
        self
    }

    #[must_use]
    pub fn value(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub fn set_value(&self, value: &str, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.set_value(value.to_string(), window, cx);
        });
    }

    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        self.set_value("", window, cx);
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    #[must_use]
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).presentation().focus_handle().clone()
    }
}

impl Render for AppInput {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.state);
        let input = if self.borderless {
            input.bordered(false).focus_bordered(false)
        } else {
            input
        };
        if self.masked {
            input.mask_toggle().into_any_element()
        } else {
            input.into_any_element()
        }
    }
}
