//! Keys screen: saved API keys (metadata only) + register a new key.

use app_design::{
    div, tokens, AnyElement, AppButton, AppLabel, AppPage, Context, IntoElement, ParentElement,
    Styled,
};
use shared::error::AppError;
use shared::types::{Group, ProviderInfo, SecretMeta};
use uuid::Uuid;

use crate::app::RootView;
use crate::screens::app;
use crate::text;

impl RootView {
    pub(crate) fn refresh_secrets(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_secrets().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(secrets) => this.secrets = secrets,
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }

    pub(crate) fn refresh_providers(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_providers().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(providers) => {
                    if this.selected_provider.is_none() {
                        this.selected_provider = providers.first().map(|p| p.id.clone());
                    }
                    this.providers = providers;
                }
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }

    fn select_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        self.selected_provider = Some(provider);
        cx.notify();
    }

    fn select_key(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.selected_key = Some(id);
        self.set_status(text::keys::selected().to_string(), cx);
    }
}

pub(crate) fn save_secret(view: &mut RootView, cx: &mut Context<RootView>) {
    if view.busy {
        return;
    }
    let name = RootView::input_value(&view.secret_name, cx)
        .trim()
        .to_string();
    let value = RootView::input_value(&view.secret_value, cx);
    let Some(provider) = view.selected_provider.clone() else {
        view.set_status(text::keys::pick_provider_first().to_string(), cx);
        return;
    };
    if name.is_empty() || value.is_empty() {
        view.set_status(text::keys::name_value_required().to_string(), cx);
        return;
    }
    view.busy = true;
    view.set_status(text::keys::saving().to_string(), cx);
    let api = view.api.clone();
    let rt = view.rt.clone();
    let name_req = name.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt
            .spawn(async move { api.create_secret(&name_req, &value, &provider).await })
            .await
        {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(_) => {
                    this.status = text::keys::saved(&name);
                    this.refresh_secrets(cx);
                }
                Err(e) => this.set_error(&e, cx),
            }
            cx.notify();
        });
    })
    .detach();
}

fn delete_secret(view: &mut RootView, cx: &mut Context<RootView>, id: Uuid) {
    if view.busy {
        return;
    }
    view.busy = true;
    view.set_status(text::keys::deleting().to_string(), cx);
    let api = view.api.clone();
    let rt = view.rt.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt.spawn(async move { api.delete_secret(id).await }).await {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(()) => {
                    if this.selected_key == Some(id) {
                        this.selected_key = None;
                    }
                    this.status = text::keys::deleted().to_string();
                    this.refresh_secrets(cx);
                }
                Err(e) => this.set_error(&e, cx),
            }
            cx.notify();
        });
    })
    .detach();
}

fn secret_rows(view: &RootView, cx: &mut Context<RootView>) -> Vec<AnyElement> {
    let t = tokens(cx);
    view.secrets
        .iter()
        .map(|s: &SecretMeta| {
            let id = s.id;
            let is_selected = view.selected_key == Some(id);
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .py(t.space_2)
                .child(
                    div()
                        .text_size(t.body.size)
                        .text_color(t.ink)
                        .child(text::keys::row(
                            &s.name,
                            &s.provider,
                            s.key_version,
                            &s.updated_at.format("%d/%m/%Y %H:%M").to_string(),
                            is_selected,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(t.space_2)
                        .child(
                            AppButton::new(format!("use-{id}"), text::keys::use_())
                                .ghost()
                                .disabled(view.busy || is_selected)
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    this.select_key(id, cx);
                                })),
                        )
                        .child(
                            AppButton::new(format!("del-{id}"), text::keys::delete())
                                .ghost()
                                .disabled(view.busy)
                                .on_click(cx.listener(move |this, _event, _window, cx| {
                                    delete_secret(this, cx, id);
                                })),
                        ),
                )
                .into_any_element()
        })
        .collect()
}

fn provider_buttons(view: &RootView, cx: &mut Context<RootView>) -> Vec<AnyElement> {
    view.providers
        .iter()
        .map(|p: &ProviderInfo| {
            let pid = p.id.clone();
            let is_selected = view.selected_provider.as_deref() == Some(pid.as_str());
            AppButton::new(
                format!("prov-{}", p.id),
                format!("{} ({})", p.name, p.models.join(", ")),
            )
            .ghost()
            .disabled(is_selected)
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.select_provider(pid.clone(), cx);
            }))
            .into_any_element()
        })
        .collect()
}

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let t = app(cx).clone();
    let secret_rows = secret_rows(view, cx);
    let provider_buttons = provider_buttons(view, cx);
    AppPage::new(text::keys::title())
        .child(AppLabel::new(text::keys::hint()))
        .child(if secret_rows.is_empty() {
            div()
                .text_size(t.small.size)
                .text_color(t.muted)
                .child(text::keys::empty())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(t.space_1)
                .children(secret_rows)
                .into_any_element()
        })
        .child(AppLabel::new(text::keys::new_key_label()))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(t.space_2)
                .children(provider_buttons),
        )
        .child(view.secret_name.clone())
        .child(view.secret_value.clone())
        .child(
            AppButton::new("save-secret", text::keys::save())
                .primary()
                .disabled(view.busy)
                .on_click(cx.listener(|this, _event, _window, cx| save_secret(this, cx))),
        )
}

pub(crate) async fn ensure_default_group_async(
    api: &crate::api::ApiClient,
    rt: &std::sync::Arc<tokio::runtime::Runtime>,
) -> shared::error::AppResult<Vec<Group>> {
    let join_err =
        |e: tokio::task::JoinError| AppError::Internal(crate::text::common::task_interrupted(e));
    let groups = rt
        .spawn({
            let api = api.clone();
            async move { api.list_groups().await }
        })
        .await
        .map_err(join_err)??;
    if !groups.is_empty() {
        return Ok(groups);
    }
    rt.spawn({
        let api = api.clone();
        async move { api.create_group("General").await }
    })
    .await
    .map_err(join_err)??;
    rt.spawn({
        let api = api.clone();
        async move { api.list_groups().await }
    })
    .await
    .map_err(join_err)?
}
