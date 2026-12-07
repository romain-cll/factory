//! App select: typed wrapper around gpui-kit's `Select` (single string choice).
//! The native trigger carries the chevron, so an openable field is recognizable.
//! Screens only see `AppSelectState` / `AppSelect` — never gpui-kit types.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::IndexPath;
use gpui_kit::{App, AppContext, Entity, IntoElement, RenderOnce, SharedString, Styled, Window};

/// Opaque state of an app select.
#[derive(Clone)]
pub struct AppSelectState {
    entity: Entity<SelectState<Vec<String>>>,
    value: Rc<RefCell<Option<String>>>,
}

impl AppSelectState {
    /// Creates the select with its items and optional selected index.
    pub fn new(
        items: Vec<String>,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let value = Rc::new(RefCell::new(None));
        let entity = cx.new(|cx| SelectState::new(items, selected.map(IndexPath::new), window, cx));
        let cb_value = value.clone();
        cx.subscribe(&entity, move |_entity, event, _cx| {
            if let SelectEvent::Confirm(Some(v)) = event {
                *cb_value.borrow_mut() = Some(v.clone());
            }
        })
        .detach();
        Self { entity, value }
    }

    /// Replaces the items (e.g. once providers are loaded from the API).
    pub fn set_items(&self, items: Vec<String>, window: &mut Window, cx: &mut App) {
        self.entity
            .update(cx, |state, cx| state.set_items(items, window, cx));
    }

    /// The last confirmed value, if any.
    #[must_use]
    pub fn value(&self) -> Option<String> {
        self.value.borrow().clone()
    }

    /// The wrapped entity (for `AppSelect` rendering).
    #[must_use]
    pub fn entity(&self) -> &Entity<SelectState<Vec<String>>> {
        &self.entity
    }
}

/// The select trigger (renders with its chevron).
#[derive(IntoElement)]
pub struct AppSelect {
    state: AppSelectState,
    placeholder: SharedString,
}

impl AppSelect {
    #[must_use]
    pub fn new(state: &AppSelectState) -> Self {
        Self {
            state: state.clone(),
            placeholder: SharedString::default(),
        }
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }
}

impl RenderOnce for AppSelect {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        Select::new(self.state.entity())
            .placeholder(self.placeholder)
            .w_full()
    }
}
