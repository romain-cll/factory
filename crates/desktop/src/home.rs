//! Phase connectée (Home) : secrets, appel modèle direct, agents et runs.
//! Toute l'UI passe par `app_design` (règles R1–R4).

use app_design::{
    div, ActiveTheme, AnyElement, AppButton, AppLabel, Context, IntoElement, ParentElement, Styled,
};
use shared::error::{AppError, AppResult};
use shared::types::{Group, ProviderInfo, Run, SecretMeta};
use uuid::Uuid;

use crate::app::{Phase, RootView};
use crate::session;

impl RootView {
    pub(crate) fn refresh_secrets(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_secrets().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(secrets) => this.secrets = secrets,
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn save_secret(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let name = Self::input_value(&self.secret_name, cx).trim().to_string();
        let value = Self::input_value(&self.secret_value, cx);
        let Some(provider) = self.selected_provider.clone() else {
            self.status = "Choisis d'abord un provider pour cette clé.".to_string();
            cx.notify();
            return;
        };
        if name.is_empty() || value.is_empty() {
            self.status = "Nom et valeur requis.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Enregistrement (chiffré côté serveur)…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        let name_spawn = name.clone();
        let provider_req = provider.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.create_secret(&name_spawn, &value, &provider_req).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(_) => {
                        this.status =
                            format!("Secret « {name} » enregistré (chiffré, jamais affiché).");
                        this.refresh_secrets(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn delete_secret(&mut self, cx: &mut Context<Self>, id: Uuid) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = "Suppression de la clé…".to_string();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.delete_secret(id).await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(()) => {
                        if this.selected_key == Some(id) {
                            this.selected_key = None;
                        }
                        this.status = "Clé supprimée.".to_string();
                        this.refresh_secrets(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn select_key(&mut self, cx: &mut Context<Self>, id: Uuid) {
        self.selected_key = Some(id);
        self.status = "Clé sélectionnée pour les prochains appels.".to_string();
        cx.notify();
    }

    pub(crate) fn select_provider(&mut self, cx: &mut Context<Self>, provider: String) {
        self.selected_provider = Some(provider);
        cx.notify();
    }

    pub(crate) fn refresh_providers(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt.spawn(async move { api.list_providers().await }).await {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(providers) => {
                        if this.selected_provider.is_none() {
                            this.selected_provider = providers.first().map(|p| p.id.clone());
                        }
                        this.providers = providers;
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn call_model(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let prompt = Self::input_value(&self.prompt, cx).trim().to_string();
        let Some(key) = self.selected_key else {
            self.status = "Sélectionne d'abord une clé API dans la section Secrets.".to_string();
            cx.notify();
            return;
        };
        if prompt.is_empty() {
            self.status = "Indique un prompt.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Appel du modèle via l'API (clé déchiffrée côté serveur)…".to_string();
        self.model_answer.clear();
        self.model_meta.clear();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.call_model(key, &prompt, None).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(resp) => {
                        this.model_answer = resp.content;
                        this.model_meta = format!(
                            "{} — {} tokens in / {} out — {} ms — coût journalisé dans events (tarifs sur la page officielle du provider)",
                            resp.model,
                            resp.prompt_tokens,
                            resp.completion_tokens,
                            resp.latency_ms
                        );
                        this.status = "Appel journalisé dans events (category=model).".to_string();
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn ensure_default_group(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = ensure_default_group_async(&api, &rt).await;
            let _ = this.update(cx, |this, cx| match outcome {
                Ok(groups) => {
                    this.groups = groups;
                    cx.notify();
                }
                Err(e) => {
                    this.status = format!("Erreur: {e}");
                    cx.notify();
                }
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
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(agents) => this.agents = agents,
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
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
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(runs) => this.runs = runs,
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn create_agent(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(group) = self.groups.first().cloned() else {
            self.status = "Aucun groupe disponible (attends le chargement).".to_string();
            cx.notify();
            return;
        };
        let name = Self::input_value(&self.agent_name, cx).trim().to_string();
        let mission = Self::input_value(&self.agent_mission, cx)
            .trim()
            .to_string();
        if name.is_empty() {
            self.status = "Donne un nom à l'agent.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = format!("Création de l'agent « {name} »…");
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        let group_id = group.id;
        let name_req = name.clone();
        let mission_req = mission.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.create_agent(group_id, &name_req, &mission_req).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(_) => {
                        this.status = format!("Agent « {name} » créé dans « {} ».", group.name);
                        this.refresh_agents(cx);
                    }
                    Err(e) => this.status = format!("Erreur: {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn launch_run(&mut self, cx: &mut Context<Self>, agent_id: Uuid) {
        if self.busy {
            return;
        }
        let Some(key) = self.selected_key else {
            self.status = "Sélectionne d'abord une clé API dans la section Secrets.".to_string();
            cx.notify();
            return;
        };
        let input = Self::input_value(&self.run_input, cx).trim().to_string();
        if input.is_empty() {
            self.status = "Indique un input pour le run.".to_string();
            cx.notify();
            return;
        }
        self.busy = true;
        self.status = "Run lancé (agent → modèle, journalisé)…".to_string();
        self.run_answer.clear();
        self.run_meta.clear();
        cx.notify();
        let api = self.api.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let outcome = match rt
                .spawn(async move { api.create_run(agent_id, key, &input).await })
                .await
            {
                Ok(result) => result,
                Err(e) => Err(AppError::Internal(format!("tâche interrompue: {e}"))),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match outcome {
                    Ok(resp) => {
                        this.run_answer = resp.answer.unwrap_or_default();
                        this.run_meta = format!(
                            "run {} — {} — {} tokens in / {} out — {} ms (coût journalisé dans events)",
                            resp.run.status,
                            resp.model.unwrap_or_default(),
                            resp.prompt_tokens.unwrap_or(0),
                            resp.completion_tokens.unwrap_or(0),
                            resp.latency_ms.unwrap_or(0),
                        );
                        this.status =
                            "Run terminé, journalisé (run.started + model.call).".to_string();
                        this.refresh_runs(cx);
                    }
                    Err(e) => {
                        this.status = format!("Erreur: {e}");
                        this.refresh_runs(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn logout(&mut self, cx: &mut Context<Self>) {
        session::clear();
        self.api.set_session(None, None);
        self.session = None;
        self.phase = Phase::LoginEmail;
        self.secrets.clear();
        self.agents.clear();
        self.runs.clear();
        self.groups.clear();
        self.status = "Déconnecté.".to_string();
        cx.notify();
    }

    pub(crate) fn render_home(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let email = Self::input_value(&self.email, cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_96()
            .child(AppLabel::new(format!("Connecté en tant que {email}")))
            .child(self.render_agents_section(cx))
            .child(self.render_model_section(cx))
            .child(self.render_secrets_section(cx))
            .child(
                AppButton::new("logout", "Se déconnecter")
                    .ghost()
                    .on_click(cx.listener(|this, _event, _window, cx| this.logout(cx))),
            )
    }

    fn agent_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.agents
            .iter()
            .map(|a| {
                let agent_id = a.id;
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().foreground)
                            .child(format!("{} — {} ({})", a.name, a.mission, a.status)),
                    )
                    .child(
                        AppButton::new(format!("run-{}", a.id), "Lancer un run")
                            .primary()
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.launch_run(cx, agent_id);
                            })),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn run_rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        self.runs
            .iter()
            .take(5)
            .map(|r: &Run| {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "run {} — {} — {}",
                        r.status,
                        r.kind,
                        r.created_at.format("%d/%m %H:%M")
                    ))
                    .into_any_element()
            })
            .collect()
    }

    fn render_agents_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let agent_rows = self.agent_rows(cx);
        let run_rows = self.run_rows(cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(AppLabel::new("Agents"))
            .child(if agent_rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Aucun agent. Crée-en un ci-dessous.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(agent_rows)
                    .into_any_element()
            })
            .child(AppLabel::new("Input du prochain run"))
            .child(self.run_input.clone())
            .child(AppLabel::new("Nouvel agent (nom + mission)"))
            .child(self.agent_name.clone())
            .child(self.agent_mission.clone())
            .child(
                AppButton::new("create-agent", "Créer l'agent")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.create_agent(cx))),
            )
            .child(AppLabel::new("Dernier run"))
            .child(if self.run_answer.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(self.run_answer.clone())
                    .into_any_element()
            })
            .child(if self.run_meta.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.run_meta.clone())
                    .into_any_element()
            })
            .child(AppLabel::new("Runs récents"))
            .child(if run_rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Aucun run pour l'instant.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(run_rows)
                    .into_any_element()
            })
    }

    fn render_model_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(AppLabel::new(
                "Appel modèle (clé envoyée au serveur, jamais au client)",
            ))
            .child(self.prompt.clone())
            .child(
                AppButton::new("call-model", "Appeler le modèle")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.call_model(cx))),
            )
            .child(if self.model_answer.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(self.model_answer.clone())
                    .into_any_element()
            })
            .child(if self.model_meta.is_empty() {
                div().into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.model_meta.clone())
                    .into_any_element()
            })
    }

    fn secret_rows(&self, cx: &mut Context<Self>, selected_key: Option<Uuid>) -> Vec<AnyElement> {
        self.secrets
            .iter()
            .map(|s: &SecretMeta| {
                let id = s.id;
                let is_selected = selected_key == Some(id);
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().foreground)
                            .child(format!(
                                "{} ({}) — clé v{}, maj le {}{}",
                                s.name,
                                s.provider,
                                s.key_version,
                                s.updated_at.format("%d/%m/%Y %H:%M"),
                                if is_selected {
                                    " — SÉLECTIONNÉE"
                                } else {
                                    ""
                                }
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                AppButton::new(format!("use-{}", s.id), "Utiliser")
                                    .ghost()
                                    .disabled(self.busy || is_selected)
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        this.select_key(cx, id);
                                    })),
                            )
                            .child(
                                AppButton::new(format!("del-{}", s.id), "Supprimer")
                                    .ghost()
                                    .disabled(self.busy)
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        this.delete_secret(cx, id);
                                    })),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn provider_buttons(
        &self,
        cx: &mut Context<Self>,
        selected_provider: Option<&str>,
    ) -> Vec<AnyElement> {
        self.providers
            .iter()
            .map(|p: &ProviderInfo| {
                let pid = p.id.clone();
                let is_selected = selected_provider == Some(pid.as_str());
                AppButton::new(
                    format!("prov-{}", p.id),
                    format!("{} ({})", p.name, p.models.join(", ")),
                )
                .ghost()
                .disabled(is_selected)
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.select_provider(cx, pid.clone());
                }))
                .into_any_element()
            })
            .collect()
    }

    fn render_secrets_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let secret_rows = self.secret_rows(cx, self.selected_key);
        let provider_buttons = self.provider_buttons(cx, self.selected_provider.as_deref());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(AppLabel::new(
                "Clés API enregistrées (la valeur n'est jamais affichée ni renvoyée ; les appels passent par l'id)",
            ))
            .child(if secret_rows.is_empty() {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Aucune clé pour l'instant.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(secret_rows)
                    .into_any_element()
            })
            .child(AppLabel::new("Nouvelle clé — choisis le provider (tarifs sur sa page officielle)"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .children(provider_buttons),
            )
            .child(self.secret_name.clone())
            .child(self.secret_value.clone())
            .child(
                AppButton::new("save-secret", "Enregistrer la clé")
                    .primary()
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _event, _window, cx| this.save_secret(cx))),
            )
    }
}

pub(crate) fn spawn_home_loads(view: &mut RootView, cx: &mut Context<RootView>) {
    view.ensure_default_group(cx);
    view.refresh_agents(cx);
    view.refresh_runs(cx);
    view.refresh_secrets(cx);
    view.refresh_providers(cx);
}

async fn ensure_default_group_async(
    api: &crate::api::ApiClient,
    rt: &std::sync::Arc<tokio::runtime::Runtime>,
) -> AppResult<Vec<Group>> {
    let join_err =
        |e: tokio::task::JoinError| AppError::Internal(format!("tâche interrompue: {e}"));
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
        async move { api.create_group("Général").await }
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
