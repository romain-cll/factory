//! One execution of a session: project the transcript, stream the provider,
//! record the turn, run its calls, publish. It holds the session for its whole
//! life, so a second execution cannot start; inputs arriving meanwhile wait in
//! the queue and are drained at the next tool boundary, which makes a burst of
//! three messages cost one turn, not three.

use std::time::{Duration, Instant};

use chrono::Utc;
use futures_util::StreamExt;
use uuid::Uuid;

use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{
    self, ChatEvent, ChatResponse, ChatStreamBuilder, ChatToolCall, DEFAULT_MAX_TOKENS,
};
use shared::projection::{project, SessionPrompt};
use shared::tool::ToolResult;
use shared::transcript::{Entry, ToolCall};
use shared::types::{Agent, Session, SessionStatus, WsEvent};

use super::drain::{commit_and_drain, commit_entries, commit_stopped};
use super::publish::publish;
use super::wake::log_event;
use super::{finish, load};
use crate::models::{elapsed_ms, ResolvedStream, Turn};
use crate::routes::AppState;
use crate::tools::{self, Outcome, ToolContext};
use crate::ws;

/// How long streamed text is buffered before a room push, so a fast provider does
/// not cost one WebSocket frame per token.
const DELTA_FLUSH: Duration = Duration::from_millis(50);

/// Hard cap of turns in one execution: a model that keeps calling unknown tools
/// cannot spin forever.
const MAX_TURNS: usize = 12;

/// What a session without a destination is told once its answer reached nobody.
const REMINDER: &str = "Your last answer reached nobody: this session has no destination yet. Find where you work, then answer again.";

/// Runs an execution to its end and records how it ended. Nothing escapes: a
/// failure becomes `failed` with its code, a stop is already `cancelled`.
pub async fn execute_session(state: AppState, tenant_id: Uuid, session_id: Uuid) {
    if let Err(error) = run(&state, tenant_id, session_id).await {
        let code = error.code().to_string();
        let message = error.to_string();
        tracing::warn!(%session_id, code = %code, "session execution ended in a failure");
        if let Err(e) = finish(
            &state,
            tenant_id,
            session_id,
            SessionStatus::Failed,
            Some((&code, message)),
        )
        .await
        {
            tracing::error!(error = %e, %session_id, "could not mark the session as failed");
        }
    }
    state.stops.clear(session_id);
}

async fn run(state: &AppState, tenant_id: Uuid, session_id: Uuid) -> AppResult<()> {
    let session = load(state, tenant_id, session_id).await?;
    let agent = load_agent(state, tenant_id, session.agent_id).await?;
    let key_id = load_key(state, tenant_id).await?;
    let mut cancel = state.stops.register(session_id);
    let mut reminded = false;
    let offered = tools::offered();

    for _ in 0..MAX_TURNS {
        let committed = commit_and_drain(state, tenant_id, session_id, Vec::new()).await?;
        let transcript = committed.transcript;

        let destination = destination(state, tenant_id, &session).await?;
        let prompt = SessionPrompt {
            mission: &agent.mission,
            destination: destination.as_deref(),
            model: agent.model.as_deref().unwrap_or_default(),
            max_tokens: DEFAULT_MAX_TOKENS,
            tools: offered.clone(),
        };
        let request = project(&transcript, &prompt);

        let started = Instant::now();
        let call = state
            .gateway
            .stream_for_key(
                &state.pool,
                &state.master_key,
                tenant_id,
                key_id,
                Turn {
                    model: agent.model.clone(),
                    messages: request.messages,
                    tools: request.tools,
                },
            )
            .await?;
        let outcome = stream_turn(state, &session, agent.id, call, &mut cancel, started).await?;
        let answer = match outcome {
            TurnOutcome::Done(answer) => answer,
            TurnOutcome::Stopped(text) => {
                commit_stopped(state, tenant_id, session_id, text).await?;
                return Ok(());
            }
        };
        log_provider_call(state, &session, key_id, &answer).await?;

        let entry = assistant_entry(&answer.response);
        if answer.response.calls.is_empty() {
            let committed = commit_entries(state, tenant_id, session_id, vec![entry]).await?;
            if committed.queued > 0 {
                continue;
            }
            if session.thread_root_id.is_none() {
                if reminded {
                    return Err(AppError::coded(
                        ErrorCode::MissingDestination,
                        409,
                        "the session produced text but has no destination to publish in",
                    ));
                }
                reminded = true;
                commit_and_drain(
                    state,
                    tenant_id,
                    session_id,
                    vec![Entry::User {
                        id: Uuid::new_v4(),
                        at: Utc::now(),
                        text: REMINDER.to_string(),
                    }],
                )
                .await?;
                continue;
            }
            publish(state, tenant_id, &session, &answer.response.content).await?;
            return Ok(());
        }

        if record_calls(
            state,
            &session,
            tenant_id,
            session_id,
            entry,
            &answer.response.calls,
        )
        .await?
        {
            return Ok(());
        }
    }

    Err(AppError::coded(
        ErrorCode::TooManySteps,
        500,
        format!("the session took {MAX_TURNS} turns without finishing"),
    ))
}

/// One finished turn, with what the log needs about how it was obtained.
struct Answer {
    response: ChatResponse,
    provider: String,
    first_token_ms: Option<u64>,
}

/// How a streamed turn ended.
enum TurnOutcome {
    /// The provider closed the stream: text, calls and usage are final.
    Done(Answer),
    /// A stop aborted the stream; the text produced so far is kept.
    Stopped(String),
}

/// Consumes the provider stream, pushing the text into the channel room as it
/// arrives, and assembles the turn.
async fn stream_turn(
    state: &AppState,
    session: &Session,
    agent_id: Uuid,
    call: ResolvedStream,
    cancel: &mut tokio::sync::oneshot::Receiver<()>,
    started: Instant,
) -> AppResult<TurnOutcome> {
    let mut sink = DeltaSink {
        state,
        channel_id: session.channel_id,
        session_id: session.id,
        agent_id,
        buffer: String::new(),
    };
    let mut builder = ChatStreamBuilder::new();
    let mut first_token_ms = None;
    let mut flush = tokio::time::interval(DELTA_FLUSH);
    let model = call.model.clone();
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
            _ = &mut *cancel => {
                sink.flush();
                return Ok(TurnOutcome::Stopped(builder.finish(&model, 0).content));
            }
            _ = flush.tick() => sink.flush(),
        }
    }
    sink.flush();
    Ok(TurnOutcome::Done(Answer {
        response: builder.finish(&model, elapsed_ms(started)),
        provider: call.provider,
        first_token_ms,
    }))
}

fn assistant_entry(response: &ChatResponse) -> Entry {
    Entry::Assistant {
        id: Uuid::new_v4(),
        at: Utc::now(),
        text: response.content.clone(),
        calls: response.calls.iter().map(tool_call_of).collect(),
    }
}

fn tool_call_of(call: &ChatToolCall) -> ToolCall {
    ToolCall {
        id: call.id.clone(),
        name: call.name.clone(),
        args: serde_json::from_str(&call.arguments)
            .unwrap_or_else(|_| serde_json::Value::String(call.arguments.clone())),
    }
}

/// Runs the calls of a turn and records them with the assistant entry that asked
/// for them. Returns whether the session is now waiting for a person, in which
/// case it is finished for this execution.
async fn record_calls(
    state: &AppState,
    session: &Session,
    tenant_id: Uuid,
    session_id: Uuid,
    entry: Entry,
    calls: &[ChatToolCall],
) -> AppResult<bool> {
    let outcomes = run_calls(state, session, tenant_id, calls).await?;
    let waiting = outcomes
        .iter()
        .filter(|(_, result)| result.is_none())
        .count();
    if waiting == 1 && outcomes.len() == 1 {
        commit_entries(state, tenant_id, session_id, vec![entry]).await?;
        if let Some(session) = finish(
            state,
            tenant_id,
            session_id,
            SessionStatus::WaitingUser,
            None,
        )
        .await?
        {
            super::broadcast(state, &session);
        }
        return Ok(true);
    }

    let mut entries = Vec::with_capacity(outcomes.len() + 1);
    entries.push(entry);
    for (tool_call, outcome) in outcomes {
        let result = outcome.unwrap_or_else(|| {
            ToolResult::error("a call that waits for a person must be the only call of the turn")
        });
        entries.push(Entry::Tool {
            id: Uuid::new_v4(),
            at: Utc::now(),
            call_id: tool_call.id,
            name: tool_call.name,
            content: result.content,
            is_error: result.is_error,
        });
    }
    commit_and_drain(state, tenant_id, session_id, entries).await?;
    Ok(false)
}

/// Runs the calls of one turn, in the order the model made them, and logs each
/// one without ever logging its arguments nor its content. `None` marks a call
/// left open for a person.
async fn run_calls(
    state: &AppState,
    session: &Session,
    tenant_id: Uuid,
    calls: &[ChatToolCall],
) -> AppResult<Vec<(ToolCall, Option<ToolResult>)>> {
    let context = ToolContext {
        state,
        session,
        tenant_id,
    };
    let mut outcomes = Vec::with_capacity(calls.len());
    for call in calls {
        let tool_call = tool_call_of(call);
        log_event(
            state,
            session,
            "tool",
            "call",
            serde_json::json!({ "name": tool_call.name }),
        )
        .await?;
        let started = Instant::now();
        match tools::dispatch(&context, &tool_call).await {
            Outcome::Result(result) => {
                log_event(
                    state,
                    session,
                    "tool",
                    "result",
                    serde_json::json!({
                        "name": tool_call.name,
                        "duration_ms": elapsed_ms(started),
                        "is_error": result.is_error,
                    }),
                )
                .await?;
                outcomes.push((tool_call, Some(result)));
            }
            Outcome::Waits => outcomes.push((tool_call, None)),
        }
    }
    Ok(outcomes)
}

/// Buffers the text of a streaming answer and pushes it to the channel room in
/// batches.
struct DeltaSink<'a> {
    state: &'a AppState,
    channel_id: Option<Uuid>,
    session_id: Uuid,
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
            &WsEvent::SessionDelta {
                channel_id,
                session_id: self.session_id,
                agent_id: self.agent_id,
                delta,
            },
        );
    }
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

/// The key a session calls its provider with: the first of the workspace, until a
/// setting says otherwise.
async fn load_key(state: &AppState, tenant_id: Uuid) -> AppResult<Uuid> {
    sqlx::query_scalar!(
        r#"SELECT id FROM secrets WHERE tenant_id = $1 ORDER BY updated_at LIMIT 1"#,
        tenant_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| {
        AppError::coded(
            ErrorCode::SecretNotFound,
            422,
            "no provider key in this workspace".to_string(),
        )
    })
}

/// Where the session publishes, in words. Never resolved by the model: the row
/// already carries the ids, so this is context, and publishing needs no argument.
async fn destination(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
) -> AppResult<Option<String>> {
    let (Some(channel_id), Some(thread_root_id)) = (session.channel_id, session.thread_root_id)
    else {
        return Ok(None);
    };
    let row = sqlx::query!(
        r#"SELECT c.name AS "channel", m.body AS "root",
                  a.name AS "account?", ag.name AS "agent?"
           FROM channels c
           JOIN messages m ON m.tenant_id = c.tenant_id AND m.id = $3
           LEFT JOIN accounts a ON a.id = m.actor_account_id
           LEFT JOIN agents ag ON ag.id = m.actor_agent_id
           WHERE c.tenant_id = $1 AND c.id = $2"#,
        tenant_id,
        channel_id,
        thread_root_id
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(AppError::Database)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let channel = row
        .channel
        .unwrap_or_else(|| "an unnamed channel".to_string());
    let title = first_line(&row.root, 80);
    let author = row
        .account
        .map(|name| format!("@{name}"))
        .or_else(|| row.agent.map(|name| format!("agent {name}")))
        .unwrap_or_else(|| "someone".to_string());
    Ok(Some(format!(
        "#{channel}, thread \"{title}\" started by {author}"
    )))
}

/// First line of a message, cut at `max_chars` on a word boundary when it fits a
/// line at all: a thread is named by the first thing said in it.
fn first_line(body: &str, max_chars: usize) -> String {
    let line = body.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= max_chars {
        return line.to_string();
    }
    let cut: String = line.chars().take(max_chars).collect();
    match cut.rsplit_once(' ') {
        Some((head, _)) => head.to_string(),
        None => cut,
    }
}

/// Logs the provider call: usage, cost and latency, never the prompt nor the
/// answer.
async fn log_provider_call(
    state: &AppState,
    session: &Session,
    key_id: Uuid,
    answer: &Answer,
) -> AppResult<()> {
    let mut data = model::model_call_event_data(&answer.response);
    data["provider"] = serde_json::json!(answer.provider);
    data["secret_id"] = serde_json::json!(key_id);
    data["streamed"] = serde_json::json!(true);
    data["first_token_ms"] = serde_json::json!(answer.first_token_ms);
    log_event(state, session, "model", "call", data).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str, name: &str, arguments: &str) -> ChatToolCall {
        ChatToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }
    }

    #[test]
    fn a_call_keeps_its_arguments_structured_in_the_transcript() {
        let entry = tool_call_of(&call("c1", "lookup", "{\"path\":\".\"}"));
        assert_eq!(entry.id, "c1");
        assert_eq!(entry.name, "lookup");
        assert_eq!(entry.args["path"], ".");
    }

    #[test]
    fn arguments_that_are_not_json_are_kept_as_text() {
        let entry = tool_call_of(&call("c1", "lookup", "not json"));
        assert_eq!(
            entry.args,
            serde_json::Value::String("not json".to_string())
        );
    }

    #[test]
    fn a_thread_is_named_by_its_first_line() {
        assert_eq!(
            first_line("Which service is down?\n\nmore context", 80),
            "Which service is down?"
        );
        assert_eq!(first_line("   ", 80), "");
        let long = "a".repeat(100);
        assert_eq!(first_line(&long, 10).chars().count(), 10);
        let words = "hello wide world of threads";
        assert_eq!(first_line(words, 12), "hello wide");
    }
}
