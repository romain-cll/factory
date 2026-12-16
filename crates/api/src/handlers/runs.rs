//! `runs` table (state), logged in `events` (category `run` + `model`) with
//! `run_id` and `actor_agent_id`. The details (prompt, response) stay out of the log.
//! Every status change is broadcast on the run's channel WebSocket room, and so
//! is the text while it is being written: the answer streams before it exists in
//! `messages`.

use std::time::{Duration, Instant};

use axum::{
    extract::{Extension, Path, State},
    Json,
};
use futures_util::StreamExt;
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{AppError, AppResult, ErrorCode},
    model::{self, ChatEvent, ChatResponse, ChatStreamBuilder},
    types::{Agent, CreateRun, Message, Run, RunResponse, WsEvent},
};

use crate::handlers::channels::post_agent_message;
use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::models::{elapsed_ms, Turn};
use crate::routes::AppState;
use crate::ws;

/// How long streamed text is buffered before a room push, so a fast provider
/// does not cost one WebSocket frame per token.
const DELTA_FLUSH: Duration = Duration::from_millis(50);

#[utoipa::path(post, path = "/api/v1/agents/{id}/runs", tag = "runs", params(("id" = uuid::Uuid, Path, description = "Agent id")), request_body = shared::types::CreateRun, responses((status = 200, description = "Run launched", body = shared::types::RunResponse), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn create_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(agent_id): Path<Uuid>,
    Json(payload): Json<CreateRun>,
) -> AppResult<Json<RunResponse>> {
    payload.validate().map_err(|e| AppError::validation(&e))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let agent = load_agent(&state, tenant_id, agent_id).await?;
    let run = insert_run(&state, tenant_id, agent.id, None, None, None).await?;
    execute_run(&state, tenant_id, agent, run, &payload.input, payload.key).await
}

/// Starts an agent run in the background (e.g. woken by a mention in a channel)
/// and returns the `running` row immediately. Status changes are broadcast on
/// the channel's WebSocket room.
pub(crate) async fn spawn_agent_run(
    state: &AppState,
    tenant_id: Uuid,
    agent_id: Uuid,
    source: &Message,
    key_id: Uuid,
) -> AppResult<Run> {
    let agent = load_agent(state, tenant_id, agent_id).await?;
    let run = insert_run(
        state,
        tenant_id,
        agent.id,
        Some(source.channel_id),
        Some(answer_thread(source)),
        Some(source.id),
    )
    .await?;
    let state = state.clone();
    let input = source.body.clone();
    let run_bg = run.clone();
    tokio::spawn(async move {
        let _ = execute_run(&state, tenant_id, agent, run_bg, &input, key_id).await;
    });
    Ok(run)
}

/// Thread an agent answers in: the thread of the message that woke it, or that
/// message itself when it was posted at channel level. An agent never writes in
/// a channel — only a run without a source message (one it starts on its own,
/// later) would, and it is not possible yet.
fn answer_thread(source: &Message) -> Uuid {
    source.thread_root_id.unwrap_or(source.id)
}

async fn load_agent(state: &AppState, tenant_id: Uuid, agent_id: Uuid) -> AppResult<Agent> {
    sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, name, mission, model, fallback_model, status, created_at
           FROM agents WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
        agent_id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::AgentNotFound,
            404,
            format!("agent {agent_id} not found"),
        )
    })
}

async fn insert_run(
    state: &AppState,
    tenant_id: Uuid,
    agent_id: Uuid,
    channel_id: Option<Uuid>,
    thread_root_id: Option<Uuid>,
    source_message_id: Option<Uuid>,
) -> AppResult<Run> {
    let run = sqlx::query_as!(
        Run,
        r#"INSERT INTO runs (tenant_id, channel_id, thread_root_id, source_message_id, trace_id, kind, agent_id, status, started_at)
           VALUES ($1, $2, $3, $4, uuidv7(), 'agent', $5, 'running', now())
           RETURNING id, trace_id, tenant_id, channel_id, thread_root_id, source_message_id, agent_id, kind, status, error_code, error_message,
                     started_at, ended_at, created_at"#,
        tenant_id,
        channel_id,
        thread_root_id,
        source_message_id,
        agent_id
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;

    insert_run_event(
        state,
        &run,
        "started",
        serde_json::json!({ "agent_id": agent_id }),
    )
    .await?;
    broadcast_run(state, &run);
    Ok(run)
}

async fn execute_run(
    state: &AppState,
    tenant_id: Uuid,
    agent: Agent,
    run: Run,
    input: &str,
    key_id: Uuid,
) -> AppResult<Json<RunResponse>> {
    let started = Instant::now();
    match stream_answer(state, tenant_id, &agent, &run, input, key_id, started).await {
        Ok(call) => {
            let mut data = model::model_call_event_data(&call.response);
            data["provider"] = serde_json::json!(call.provider);
            data["secret_id"] = serde_json::json!(key_id);
            data["streamed"] = serde_json::json!(true);
            data["first_token_ms"] = serde_json::json!(call.first_token_ms);
            sqlx::query!(
                r#"INSERT INTO events (tenant_id, channel_id, run_id, trace_id, actor_agent_id, category, type, data)
                   VALUES ($1, $2, $3, $4, $5, 'model', 'call', $6)"#,
                tenant_id,
                run.channel_id,
                run.id,
                run.trace_id,
                agent.id,
                data
            )
            .execute(&state.pool)
            .await
            .map_err(AppError::Database)?;

            let run = update_run_status(state, run.id, tenant_id, "done", None, None).await?;

            if let Some(channel_id) = run.channel_id {
                if let Err(e) = post_agent_message(
                    state,
                    tenant_id,
                    channel_id,
                    run.thread_root_id,
                    agent.id,
                    run.id,
                    &call.response.content,
                )
                .await
                {
                    tracing::error!(error = %e, "failed to post agent answer in channel");
                }
            }

            Ok(Json(RunResponse {
                run,
                answer: Some(call.response.content),
                model: Some(call.response.model),
                prompt_tokens: Some(call.response.prompt_tokens),
                completion_tokens: Some(call.response.completion_tokens),
                cost_eur: call.response.cost_eur,
                latency_ms: Some(call.response.latency_ms),
            }))
        }
        Err(e) => {
            let error_code = "provider_error";
            let error_message = e.to_string();
            update_run_status(
                state,
                run.id,
                tenant_id,
                "failed",
                Some(error_code),
                Some(&error_message),
            )
            .await?;
            insert_run_event(
                state,
                &run,
                "failed",
                serde_json::json!({ "error_code": error_code }),
            )
            .await?;
            Err(e)
        }
    }
}

/// Provider, answer and time to first token of a streamed turn.
struct StreamedCall {
    provider: String,
    response: ChatResponse,
    first_token_ms: Option<u64>,
}

/// Consumes the provider stream, pushing the text into the channel room as it
/// arrives, and returns the assembled answer. Nothing is written to `messages`
/// here: the streaming text is ephemeral, the message is posted once complete.
async fn stream_answer(
    state: &AppState,
    tenant_id: Uuid,
    agent: &Agent,
    run: &Run,
    input: &str,
    key_id: Uuid,
    started: Instant,
) -> AppResult<StreamedCall> {
    let messages = model::build_agent_messages(&agent.mission, input);
    let call = state
        .gateway
        .stream_for_key(
            &state.pool,
            &state.master_key,
            tenant_id,
            key_id,
            Turn {
                model: agent.model.clone(),
                messages,
                tools: Vec::new(),
            },
        )
        .await?;

    let mut sink = DeltaSink {
        state,
        channel_id: run.channel_id,
        thread_root_id: run.thread_root_id,
        run_id: run.id,
        agent_id: agent.id,
        buffer: String::new(),
    };
    let mut builder = ChatStreamBuilder::new();
    let mut first_token_ms = None;
    let mut flush = tokio::time::interval(DELTA_FLUSH);
    let mut stream = call.stream;

    loop {
        tokio::select! {
            item = stream.next() => match item {
                None => break,
                Some(Err(e)) => {
                    sink.flush();
                    return Err(e);
                }
                Some(Ok(event)) => {
                    if let ChatEvent::Delta { content } = &event {
                        if first_token_ms.is_none() {
                            first_token_ms = Some(elapsed_ms(started));
                        }
                        sink.push(content);
                    }
                    builder.push(&event);
                }
            },
            _ = flush.tick() => sink.flush(),
        }
    }
    sink.flush();

    Ok(StreamedCall {
        provider: call.provider,
        response: builder.finish(&call.model, elapsed_ms(started)),
        first_token_ms,
    })
}

/// Buffers the text of a streaming answer and pushes it to the channel room in
/// batches, so a fast provider does not cost one frame per token.
struct DeltaSink<'a> {
    state: &'a AppState,
    channel_id: Option<Uuid>,
    thread_root_id: Option<Uuid>,
    run_id: Uuid,
    agent_id: Uuid,
    buffer: String,
}

impl DeltaSink<'_> {
    fn push(&mut self, content: &str) {
        self.buffer.push_str(content);
    }

    fn flush(&mut self) {
        if self.buffer.is_empty() {
            return;
        }
        let delta = std::mem::take(&mut self.buffer);
        let Some(channel_id) = self.channel_id else {
            return;
        };
        ws::push_event(
            &self.state.ws_hub,
            channel_id,
            &WsEvent::RunDelta {
                channel_id,
                thread_root_id: self.thread_root_id,
                run_id: self.run_id,
                agent_id: self.agent_id,
                delta,
            },
        );
    }
}

async fn update_run_status(
    state: &AppState,
    run_id: Uuid,
    tenant_id: Uuid,
    status: &str,
    error_code: Option<&str>,
    error_message: Option<&str>,
) -> AppResult<Run> {
    let run = sqlx::query_as!(
        Run,
        r#"UPDATE runs SET status = $3, error_code = $4, error_message = $5, ended_at = CASE WHEN $3 IN ('done', 'failed', 'cancelled') THEN now() ELSE ended_at END
           WHERE id = $1 AND tenant_id = $2
           RETURNING id, trace_id, tenant_id, channel_id, thread_root_id, source_message_id, agent_id, kind, status, error_code, error_message,
                     started_at, ended_at, created_at"#,
        run_id,
        tenant_id,
        status,
        error_code,
        error_message
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;
    broadcast_run(state, &run);
    Ok(run)
}

fn broadcast_run(state: &AppState, run: &Run) {
    if let Some(channel_id) = run.channel_id {
        ws::push_event(
            &state.ws_hub,
            channel_id,
            &WsEvent::RunUpdated {
                channel_id,
                run: run.clone(),
            },
        );
    }
}

#[utoipa::path(get, path = "/api/v1/runs", tag = "runs", responses((status = 200, description = "Runs of the workspace", body = [shared::types::Run]), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse)))]
pub async fn list_runs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Run>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let runs = sqlx::query_as!(
        Run,
        r#"SELECT id, trace_id, tenant_id, channel_id, thread_root_id, source_message_id, agent_id, kind, status, error_code, error_message,
                  started_at, ended_at, created_at
           FROM runs WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(runs))
}

#[utoipa::path(get, path = "/api/v1/runs/{id}", tag = "runs", params(("id" = uuid::Uuid, Path, description = "Run id")), responses((status = 200, description = "Run", body = shared::types::Run), (status = 401, description = "Unauthorized", body = shared::error::ErrorResponse), (status = 404, description = "Not found", body = shared::error::ErrorResponse)))]
pub async fn get_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Run>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let run = sqlx::query_as!(
        Run,
        r#"SELECT id, trace_id, tenant_id, channel_id, thread_root_id, source_message_id, agent_id, kind, status, error_code, error_message,
                  started_at, ended_at, created_at
           FROM runs WHERE id = $1 AND tenant_id = $2"#,
        id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(ErrorCode::RunNotFound, 404, format!("run {id} not found")))?;
    Ok(Json(run))
}

async fn insert_run_event(
    state: &AppState,
    run: &Run,
    event_type: &str,
    data: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, channel_id, run_id, trace_id, actor_agent_id, category, type, data)
           VALUES ($1, $2, $3, $4, $5, 'run', $6, $7)"#,
        run.tenant_id,
        run.channel_id,
        run.id,
        run.trace_id,
        run.agent_id,
        event_type,
        data
    )
    .execute(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::answer_thread;
    use chrono::Utc;
    use shared::types::Message;
    use uuid::Uuid;

    fn message(id: Uuid, thread_root_id: Option<Uuid>) -> Message {
        Message {
            id,
            tenant_id: Uuid::nil(),
            channel_id: Uuid::nil(),
            thread_root_id,
            run_id: None,
            actor_account_id: Some(Uuid::nil()),
            actor_agent_id: None,
            kind: "text".to_string(),
            body: "hi".to_string(),
            external_origin: false,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn une_mention_dans_un_channel_repond_dans_un_fil() {
        let root = Uuid::new_v4();
        let mention = message(root, None);
        assert_eq!(answer_thread(&mention), root);
    }

    #[test]
    fn une_mention_dans_un_fil_repond_dans_le_meme_fil() {
        let root = Uuid::new_v4();
        let reply = message(Uuid::new_v4(), Some(root));
        assert_eq!(answer_thread(&reply), root);
    }
}
