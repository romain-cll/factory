//! App text field: wrapper around `Input` / `InputState` (gpui-kit) with native caret,
//! selection, IME and copy-paste. Domain events: [`AppInputEvent`].

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AbsoluteLength, AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle,
    IntoElement, Render, SharedString, Styled, Subscription, TextAlign, Window,
};

/// Events emitted by [`AppInput`], to listen to via `cx.subscribe`.
pub enum AppInputEvent {
    Change,
    Submit,
}

impl EventEmitter<AppInputEvent> for AppInput {}

type Affix = Box<dyn Fn(&App) -> AnyElement>;

pub struct AppInput {
    state: Entity<InputState>,
    masked: bool,
    prefix: Option<Affix>,
    suffix: Option<Affix>,
    width: Option<AbsoluteLength>,
    height: Option<AbsoluteLength>,
    text_size: Option<AbsoluteLength>,
    centered: bool,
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
            prefix: None,
            suffix: None,
            width: None,
            height: None,
            text_size: None,
            centered: false,
            _subscription: subscription,
        }
    }

    /// Content rendered inside the input frame, before the text (e.g. a "@").
    #[must_use]
    pub fn prefix_fn(mut self, f: impl Fn(&App) -> AnyElement + 'static) -> Self {
        self.prefix = Some(Box::new(f));
        self
    }

    /// Content rendered inside the input frame, after the text (e.g. an
    /// availability badge). Rebuilt on every render from the app state.
    #[must_use]
    pub fn suffix_fn(mut self, f: impl Fn(&App) -> AnyElement + 'static) -> Self {
        self.suffix = Some(Box::new(f));
        self
    }

    /// Fixed size of the input frame (OTP digit cells).
    #[must_use]
    pub fn sized(mut self, width: AbsoluteLength, height: AbsoluteLength) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self
    }

    /// Larger text (OTP digit cells).
    #[must_use]
    pub fn big_text(mut self, size: AbsoluteLength) -> Self {
        self.text_size = Some(size);
        self
    }

    /// Horizontally centered text (OTP digit cells).
    #[must_use]
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn set_prefix_fn(&mut self, f: impl Fn(&App) -> AnyElement + 'static) {
        self.prefix = Some(Box::new(f));
    }

    pub fn set_suffix_fn(&mut self, f: impl Fn(&App) -> AnyElement + 'static) {
        self.suffix = Some(Box::new(f));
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut input = Input::new(&self.state);
        if let Some(width) = self.width {
            input = input.w(width);
        }
        if let Some(height) = self.height {
            input = input.h(height);
        }
        if let Some(size) = self.text_size {
            input = input.text_size(size);
        }
        if self.centered {
            input = input.text_align(TextAlign::Center);
        }
        if let Some(prefix) = &self.prefix {
            input = input.prefix(prefix(cx));
        }
        if let Some(suffix) = &self.suffix {
            input = input.suffix(suffix(cx));
        }
        if self.masked {
            input.mask_toggle().into_any_element()
        } else {
            input.into_any_element()
        }
    }
}
