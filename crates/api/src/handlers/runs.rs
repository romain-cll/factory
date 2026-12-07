//! Agent runs (milestone 2: an agent running on its own). A run is a row in the
//! `runs` table (state), logged in `events` (category `run` + `model`) with
//! `run_id` and `actor_agent_id`. The details (prompt, response) stay out of the log.

use axum::{
    extract::{Extension, Path, State},
    Json,
};
use uuid::Uuid;
use validator::Validate;

use shared::{
    error::{codes, AppError, AppResult},
    model,
    types::{Agent, CreateRun, Run, RunResponse},
};

use crate::middleware::auth::{resolve_tenant, AuthAccount};
use crate::routes::AppState;

pub async fn create_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(agent_id): Path<Uuid>,
    Json(payload): Json<CreateRun>,
) -> AppResult<Json<RunResponse>> {
    payload
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let agent = sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, group_id, name, mission, model, fallback_model, status, created_at
           FROM agents WHERE id = $1 AND tenant_id = $2 AND archived_at IS NULL"#,
        agent_id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            codes::AGENT_NOT_FOUND,
            404,
            format!("agent {agent_id} not found"),
        )
    })?;

    let run = sqlx::query_as!(
        Run,
        r#"INSERT INTO runs (tenant_id, group_id, trace_id, kind, agent_id, status, started_at)
           VALUES ($1, $2, uuidv7(), 'agent', $3, 'running', now())
           RETURNING id, trace_id, tenant_id, group_id, agent_id, kind, status, error_code, error_message,
                     started_at, ended_at, created_at"#,
        tenant_id,
        agent.group_id,
        agent.id
    )
    .fetch_one(&state.pool)
    .await
    .map_err(AppError::Database)?;

    insert_run_event(
        &state,
        &run,
        "started",
        serde_json::json!({ "agent_name": agent.name }),
    )
    .await?;

    execute_run(&state, tenant_id, agent, run, payload).await
}

async fn execute_run(
    state: &AppState,
    tenant_id: Uuid,
    agent: Agent,
    run: Run,
    payload: CreateRun,
) -> AppResult<Json<RunResponse>> {
    let messages = model::build_agent_messages(&agent.mission, &payload.input);
    let model_override = agent.model.clone();
    match state
        .gateway
        .chat_for_key(
            &state.pool,
            &state.master_key,
            tenant_id,
            payload.key,
            model_override,
            messages,
        )
        .await
    {
        Ok(call) => {
            let mut data = model::model_call_event_data(&call.response);
            data["provider"] = serde_json::json!(call.provider);
            data["secret_id"] = serde_json::json!(payload.key);
            sqlx::query!(
                r#"INSERT INTO events (tenant_id, group_id, run_id, trace_id, actor_agent_id, category, type, data)
                   VALUES ($1, $2, $3, $4, $5, 'model', 'call', $6)"#,
                tenant_id,
                run.group_id,
                run.id,
                run.trace_id,
                agent.id,
                data
            )
            .execute(&state.pool)
            .await
            .map_err(AppError::Database)?;

            let run = sqlx::query_as!(
                Run,
                r#"UPDATE runs SET status = 'done', ended_at = now()
                   WHERE id = $1 AND tenant_id = $2
                   RETURNING id, trace_id, tenant_id, group_id, agent_id, kind, status, error_code, error_message,
                             started_at, ended_at, created_at"#,
                run.id,
                tenant_id
            )
            .fetch_one(&state.pool)
            .await
            .map_err(AppError::Database)?;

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
            sqlx::query!(
                r#"UPDATE runs SET status = 'failed', error_code = $2, error_message = $3, ended_at = now()
                   WHERE id = $1 AND tenant_id = $4"#,
                run.id,
                error_code,
                error_message,
                tenant_id
            )
            .execute(&state.pool)
            .await
            .map_err(AppError::Database)?;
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

pub async fn list_runs(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
) -> AppResult<Json<Vec<Run>>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let runs = sqlx::query_as!(
        Run,
        r#"SELECT id, trace_id, tenant_id, group_id, agent_id, kind, status, error_code, error_message,
                  started_at, ended_at, created_at
           FROM runs WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 50"#,
        tenant_id
    )
    .fetch_all(&state.pool)
    .await
    .map_err(AppError::Database)?;
    Ok(Json(runs))
}

pub async fn get_run(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthAccount>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Run>> {
    let tenant_id = resolve_tenant(&state.pool, auth.0).await?;
    let run = sqlx::query_as!(
        Run,
        r#"SELECT id, trace_id, tenant_id, group_id, agent_id, kind, status, error_code, error_message,
                  started_at, ended_at, created_at
           FROM runs WHERE id = $1 AND tenant_id = $2"#,
        id,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::coded(codes::RUN_NOT_FOUND, 404, format!("run {id} not found")))?;
    Ok(Json(run))
}

async fn insert_run_event(
    state: &AppState,
    run: &Run,
    event_type: &str,
    data: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO events (tenant_id, group_id, run_id, trace_id, actor_agent_id, category, type, data)
           VALUES ($1, $2, $3, $4, $5, 'run', $6, $7)"#,
        run.tenant_id,
        run.group_id,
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
