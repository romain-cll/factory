//! Model screen: direct model call through a stored key.

use app_design::{div, AppButton, AppLabel, AppPage, Context, IntoElement, ParentElement, Styled};
use shared::error::AppError;

use crate::app::RootView;
use crate::screens::app;
use crate::text;

pub(crate) fn call_model(view: &mut RootView, cx: &mut Context<RootView>) {
    if view.busy {
        return;
    }
    let prompt = RootView::input_value(&view.prompt, cx).trim().to_string();
    let Some(key) = view.selected_key else {
        view.set_status(text::model::need_key().to_string(), cx);
        return;
    };
    if prompt.is_empty() {
        view.set_status(text::model::enter_prompt().to_string(), cx);
        return;
    }
    view.busy = true;
    view.set_status(text::model::calling().to_string(), cx);
    view.model_answer.clear();
    view.model_meta.clear();
    let api = view.api.clone();
    let rt = view.rt.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt
            .spawn(async move { api.call_model(key, &prompt, None).await })
            .await
        {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(resp) => {
                    this.model_answer = resp.content;
                    this.model_meta = text::model::meta(
                        &resp.model,
                        resp.prompt_tokens,
                        resp.completion_tokens,
                        resp.latency_ms,
                    );
                    this.status = text::model::logged().to_string();
                }
                Err(e) => this.set_error(&e, cx),
            }
            cx.notify();
        });
    })
    .detach();
}

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let t = app(cx).clone();
    AppPage::new(text::model::title())
        .header_leading(crate::app::sidebar_toggle(view, cx))
        .child(AppLabel::new(text::model::hint()))
        .child(view.prompt.clone())
        .child(
            AppButton::new("call-model", text::model::call())
                .primary()
                .disabled(view.busy)
                .on_click(cx.listener(|this, _event, _window, cx| call_model(this, cx))),
        )
        .child(if view.model_answer.is_empty() {
            div().into_any_element()
        } else {
            div()
                .text_size(t.body.size)
                .line_height(t.body.leading)
                .text_color(t.ink)
                .child(view.model_answer.clone())
                .into_any_element()
        })
        .child(if view.model_meta.is_empty() {
            div().into_any_element()
        } else {
            div()
                .text_size(t.small.size)
                .line_height(t.small.leading)
                .text_color(t.muted)
                .child(view.model_meta.clone())
                .into_any_element()
        })
}
