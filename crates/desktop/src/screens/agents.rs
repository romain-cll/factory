//! Agents screen: list of agents, create one, launch runs, recent runs.

use app_design::{
    div, tokens, AnyElement, AppButton, AppLabel, AppPage, Context, IntoElement, ParentElement,
    Styled,
};
use shared::error::AppError;
use shared::types::Run;
use uuid::Uuid;

use crate::app::RootView;
use crate::screens::app;
use crate::screens::keys::ensure_default_group_async;
use crate::text;

impl RootView {
    pub(crate) fn ensure_default_group(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = ensure_default_group_async(&api, &rt).await;
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(groups) => this.groups = groups,
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }

    pub(crate) fn refresh_agents(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_agents().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(agents) => this.agents = agents,
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }

    pub(crate) fn refresh_runs(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_runs().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
            };
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(runs) => this.runs = runs,
                Err(e) => this.set_error(&e, cx),
            });
        })
        .detach();
    }
}

pub(crate) fn create_agent(view: &mut RootView, cx: &mut Context<RootView>) {
    if view.busy {
        return;
    }
    let Some(group) = view.groups.first().cloned() else {
        view.set_status(text::agents::no_group().to_string(), cx);
        return;
    };
    let name = RootView::input_value(&view.agent_name, cx)
        .trim()
        .to_string();
    let mission = RootView::input_value(&view.agent_mission, cx)
        .trim()
        .to_string();
    if name.is_empty() {
        view.set_status(text::agents::give_name().to_string(), cx);
        return;
    }
    view.busy = true;
    view.set_status(text::agents::creating(&name), cx);
    let api = view.api.clone();
    let rt = view.rt.clone();
    let group_id = group.id;
    let group_name = group.name.clone();
    let name_req = name.clone();
    let mission_req = mission.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt
            .spawn(async move { api.create_agent(group_id, &name_req, &mission_req).await })
            .await
        {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(_) => {
                    this.status = text::agents::created(&name, &group_name);
                    this.refresh_agents(cx);
                }
                Err(e) => this.set_error(&e, cx),
            }
            cx.notify();
        });
    })
    .detach();
}

pub(crate) fn launch_run(view: &mut RootView, cx: &mut Context<RootView>, agent_id: Uuid) {
    if view.busy {
        return;
    }
    let Some(key) = view.selected_key else {
        view.set_status(text::agents::need_key().to_string(), cx);
        return;
    };
    let input = RootView::input_value(&view.run_input, cx)
        .trim()
        .to_string();
    if input.is_empty() {
        view.set_status(text::agents::enter_input().to_string(), cx);
        return;
    }
    view.busy = true;
    view.set_status(text::agents::launching().to_string(), cx);
    view.run_answer.clear();
    view.run_meta.clear();
    let api = view.api.clone();
    let rt = view.rt.clone();
    cx.spawn(async move |this, cx| {
        let outcome = match rt
            .spawn(async move { api.create_run(agent_id, key, &input).await })
            .await
        {
            Ok(result) => result,
            Err(e) => Err(AppError::Internal(crate::text::common::task_interrupted(e))),
        };
        let _ = this.update(cx, |this, cx| {
            this.busy = false;
            match outcome {
                Ok(resp) => {
                    this.run_answer = resp.answer.unwrap_or_default();
                    this.run_meta = text::agents::run_meta(
                        &resp.run.status,
                        &resp.model.unwrap_or_default(),
                        resp.prompt_tokens.unwrap_or(0),
                        resp.completion_tokens.unwrap_or(0),
                        resp.latency_ms.unwrap_or(0),
                    );
                    this.status = text::agents::run_finished().to_string();
                    this.refresh_runs(cx);
                }
                Err(e) => {
                    this.set_error(&e, cx);
                    this.refresh_runs(cx);
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn agent_rows(view: &RootView, cx: &mut Context<RootView>) -> Vec<AnyElement> {
    let t = tokens(cx);
    view.agents
        .iter()
        .map(|a| {
            let agent_id = a.id;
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
                        .child(text::agents::row(&a.name, &a.mission, &a.status)),
                )
                .child(
                    AppButton::new(format!("run-{}", a.id), text::agents::launch_run())
                        .primary()
                        .disabled(view.busy)
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            launch_run(this, cx, agent_id);
                        })),
                )
                .into_any_element()
        })
        .collect()
}

fn run_rows(view: &RootView, cx: &mut Context<RootView>) -> Vec<AnyElement> {
    let t = tokens(cx);
    view.runs
        .iter()
        .take(5)
        .map(|r: &Run| {
            div()
                .text_size(t.small.size)
                .text_color(t.muted)
                .child(text::agents::run_row(
                    &r.status,
                    &r.kind,
                    &r.created_at.format("%d/%m %H:%M").to_string(),
                ))
                .into_any_element()
        })
        .collect()
}

pub(crate) fn render(view: &mut RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let t = app(cx).clone();
    let agent_rows = agent_rows(view, cx);
    let run_rows = run_rows(view, cx);
    AppPage::new(text::agents::title())
        .child(AppLabel::new(text::agents::title()))
        .child(if agent_rows.is_empty() {
            div()
                .text_size(t.small.size)
                .text_color(t.muted)
                .child(text::agents::empty())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(t.space_1)
                .children(agent_rows)
                .into_any_element()
        })
        .child(AppLabel::new(text::agents::run_input_label()))
        .child(view.run_input.clone())
        .child(AppLabel::new(text::agents::new_agent_label()))
        .child(view.agent_name.clone())
        .child(view.agent_mission.clone())
        .child(
            AppButton::new("create-agent", text::agents::create())
                .primary()
                .disabled(view.busy)
                .on_click(cx.listener(|this, _event, _window, cx| create_agent(this, cx))),
        )
        .child(AppLabel::new(text::agents::latest_run()))
        .child(if view.run_answer.is_empty() {
            div().into_any_element()
        } else {
            div()
                .text_size(t.body.size)
                .text_color(t.ink)
                .child(view.run_answer.clone())
                .into_any_element()
        })
        .child(if view.run_meta.is_empty() {
            div().into_any_element()
        } else {
            div()
                .text_size(t.small.size)
                .text_color(t.muted)
                .child(view.run_meta.clone())
                .into_any_element()
        })
        .child(AppLabel::new(text::agents::recent_runs()))
        .child(if run_rows.is_empty() {
            div()
                .text_size(t.small.size)
                .text_color(t.muted)
                .child(text::agents::no_run())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(t.space_1)
                .children(run_rows)
                .into_any_element()
        })
}
