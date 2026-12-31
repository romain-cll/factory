//! One execution of a session: project the transcript, stream the provider,
//! record the turn, run its calls, publish. It holds the session for its whole
//! life, so a second execution cannot start; inputs arriving meanwhile wait in
//! the queue and are drained at the next tool boundary, which makes a burst of
//! three messages cost one turn, not three.

use std::time::{Duration, Instant};

use chrono::Utc;
use futures_util::StreamExt;
use sqlx::PgConnection;
use uuid::Uuid;

use shared::cascade::{resolve_model, resolve_usize, Chain};
use shared::error::{AppError, AppResult, ErrorCode};
use shared::model::{
    self, ChatEvent, ChatRequest, ChatResponse, ChatStreamBuilder, ChatToolCall, DEFAULT_MAX_TOKENS,
};
use shared::projection::{project, SessionPrompt};
use shared::settings::SettingKey;
use shared::tool::ToolResult;
use shared::transcript::{Entry, ToolCall};
use shared::types::{Agent, Session, SessionStatus};

use super::drain::{close_open_calls, commit_and_drain, commit_entries, commit_stopped};
use super::wake::log_event;
use super::{finish, load};
use crate::models::{elapsed_ms, ResolvedStream, Turn};
use crate::routes::AppState;
use crate::tools::{self, Outcome, ToolContext};

/// How long streamed text is buffered before a room push, so a fast provider does
/// not cost one WebSocket frame per token.
const DELTA_FLUSH: Duration = Duration::from_millis(50);

/// Hard cap of turns in one execution: a model that keeps calling unknown tools
/// cannot spin forever.
const MAX_TURNS: usize = 12;

/// The defensive fallback of `limits.tool_output_chars` when no row resolves:
/// only reachable in a hand-edited database, since every workspace holds a
/// seeded row for this key. The historical cap, never a catalogue lookup at
/// read time (Decision 2).
const FALLBACK_TOOL_OUTPUT_CHARS: usize = 20_000;

/// What a session without a destination is told once its answer reached nobody.
/// Sent once when an execution ends without anything published: the conclusion
/// stays private, so the thread would learn nothing.
pub(crate) const NOTHING_SAID: &str = "You finished without a message in the thread: nobody saw your work. Say what a person must know with the tool that writes in the thread, then finish.";

pub(crate) const REMINDER: &str = "Your last answer reached nobody: this session has no destination yet. Find where you work, then answer again.";

/// Runs an execution to its end and records how it ended. Nothing escapes: a
/// failure becomes `failed` with its code, a stop is already `cancelled`. The
/// `execution_id` is the fence of this execution: the heartbeat renews only this
/// execution's lease, and the finishing `UPDATE` matches only this execution, so
/// a late outcome of a dead worker can never overwrite a newer execution.
pub async fn execute_session(
    state: AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    execution_id: Uuid,
) {
    let heartbeat = super::spawn_heartbeat(&state, tenant_id, session_id, execution_id);
    if let Err(error) = run(&state, tenant_id, session_id, execution_id).await {
        let code = error.code().to_string();
        let message = error.to_string();
        tracing::warn!(%session_id, code = %code, "session execution ended in a failure");
        if let Err(e) = finish(
            &state,
            tenant_id,
            session_id,
            execution_id,
            SessionStatus::Failed,
            Some((&code, message)),
        )
        .await
        {
            tracing::error!(error = %e, %session_id, "could not mark the session as failed");
        }
    }
    heartbeat.abort();
    state.aborts.clear(session_id);
}

async fn run(
    state: &AppState,
    tenant_id: Uuid,
    session_id: Uuid,
    execution_id: Uuid,
) -> AppResult<()> {
    close_open_calls(state, tenant_id, session_id).await?;
    let session = load(state, tenant_id, session_id).await?;
    load_agent(state, tenant_id, session.agent_id).await?;
    let family = resolve_model_family(state, tenant_id, &session).await?;
    let instructions = super::instructions(state, tenant_id, &session).await?;
    let tool_output_chars = resolve_tool_output_chars(state, tenant_id, &session).await?;
    let scope = CallScope {
        state,
        session: &session,
        tenant_id,
        session_id,
        execution_id,
        tool_output_chars,
    };
    let mut cancel = state.aborts.register(session_id);
    let mut reminded = false;
    let offered = tools::offered();

    for _ in 0..MAX_TURNS {
        let committed = commit_and_drain(state, tenant_id, session_id, Vec::new()).await?;
        let transcript = committed.transcript;

        let destination = destination(state, tenant_id, &session).await?;
        let started = Instant::now();
        let mut attempt = family.model.as_str();
        let outcome = loop {
            let prompt = SessionPrompt {
                instructions: &instructions,
                destination: destination.as_deref(),
                model: attempt,
                max_tokens: DEFAULT_MAX_TOKENS,
                tools: offered.clone(),
            };
            let request = project(&transcript, &prompt);
            let result = call_provider(
                state,
                &session,
                family.key_id,
                attempt,
                request,
                &mut cancel,
                started,
            )
            .await;
            match result {
                Ok(outcome) => break outcome,
                Err(failure) => {
                    let retry = failure.error.code() == ErrorCode::ProviderCallFailed.as_str()
                        && !failure.emitted
                        && attempt == family.model.as_str()
                        && family.fallback_model.as_deref() != Some(attempt)
                        && family.fallback_model.is_some();
                    if retry {
                        if let Some(fallback) = family.fallback_model.as_deref() {
                            tracing::warn!(
                                %session_id,
                                from = %attempt,
                                to = %fallback,
                                "primary model failed before any token; retrying with the fallback model"
                            );
                            attempt = fallback;
                            continue;
                        }
                    }
                    return Err(failure.error);
                }
            }
        };
        let answer = match outcome {
            TurnOutcome::Done(answer) => answer,
            TurnOutcome::Stopped(text) => {
                commit_stopped(state, tenant_id, session_id, text).await?;
                return Ok(());
            }
        };
        log_provider_call(state, &session, family.key_id, &answer).await?;

        let entry = assistant_entry(&answer.response);
        if answer.response.calls.is_empty() {
            let closing = end_of_turn(state, &session, execution_id, entry, &mut reminded).await?;
            if closing == TurnEnd::Close {
                return Ok(());
            }
            continue;
        }

        let recorded = record_calls(&scope, entry, &answer.response.calls).await?;
        if recorded.waiting {
            return Ok(());
        }
    }

    Err(AppError::coded(
        ErrorCode::TooManySteps,
        500,
        format!("the session took {MAX_TURNS} turns without finishing"),
    ))
}

/// What to do with a turn that asked for no call: either the execution goes on with
/// one more turn, or it is over.
#[derive(PartialEq, Eq)]
enum TurnEnd {
    Continue,
    Close,
}

/// The end of an execution: nothing more to call. A session says something in the
/// thread before it stops, so an execution that published nothing gets one reminder
/// turn - its conclusion stays private, and silence teaches the thread nothing.
/// Whether the execution published is read from the transcript marker keyed by
/// its `execution_id`, not from process memory: a relayed execution still sees
/// what its dead incarnation published (D7).
async fn end_of_turn(
    state: &AppState,
    session: &Session,
    execution_id: Uuid,
    entry: Entry,
    reminded: &mut bool,
) -> AppResult<TurnEnd> {
    let tenant_id = session.tenant_id;
    let session_id = session.id;
    let committed = commit_entries(state, tenant_id, session_id, vec![entry]).await?;
    if committed.queued > 0 {
        return Ok(TurnEnd::Continue);
    }
    let published = committed.transcript.has_published_marker(execution_id);
    let next_text = if session.thread_root_id.is_none() {
        Some(REMINDER)
    } else if !published && !*reminded {
        Some(NOTHING_SAID)
    } else {
        None
    };
    if let Some(text) = next_text {
        if *reminded {
            return Err(AppError::coded(
                ErrorCode::MissingDestination,
                409,
                "the session produced text but has no destination to publish in",
            ));
        }
        *reminded = true;
        commit_and_drain(
            state,
            tenant_id,
            session_id,
            vec![Entry::User {
                id: Uuid::new_v4(),
                at: Utc::now(),
                text: text.to_string(),
            }],
        )
        .await?;
        return Ok(TurnEnd::Continue);
    }
    if let Some(session) = finish(
        state,
        tenant_id,
        session_id,
        execution_id,
        SessionStatus::Done,
        None,
    )
    .await?
    {
        super::broadcast(state, &session).await;
    }
    Ok(TurnEnd::Close)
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

/// A turn that failed, with whether any delta reached the room: the fallback
/// model only retries when nothing was emitted, so ephemeral room frames are
/// never duplicated (docs/design-model-plugging.md D3).
struct TurnFailure {
    error: AppError,
    emitted: bool,
}

/// One provider attempt for a turn: resolve the stored key, open the stream,
/// consume it. A failure before the stream opens never emitted anything.
async fn call_provider(
    state: &AppState,
    session: &Session,
    key_id: Uuid,
    model: &str,
    request: ChatRequest,
    cancel: &mut tokio::sync::oneshot::Receiver<()>,
    started: Instant,
) -> Result<TurnOutcome, TurnFailure> {
    let call = state
        .gateway
        .stream_for_key(
            &state.pool,
            &state.master_key,
            session.tenant_id,
            key_id,
            Turn {
                model: Some(model.to_string()),
                messages: request.messages,
                tools: request.tools,
            },
        )
        .await
        .map_err(|error| TurnFailure {
            error,
            emitted: false,
        })?;
    stream_turn(state, session, session.agent_id, call, cancel, started).await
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
) -> Result<TurnOutcome, TurnFailure> {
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
                    sink.flush().await;
                    return Err(TurnFailure {
                        error: e,
                        emitted: first_token_ms.is_some(),
                    });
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
                sink.flush().await;
                return Ok(TurnOutcome::Stopped(builder.finish(&model, 0).content));
            }
            _ = flush.tick() => sink.flush().await,
        }
    }
    sink.flush().await;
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

/// What one call of the turn produced: its result, the message it published, or the
/// question a person reads.
enum Ran {
    Result(ToolResult),
    Published(ToolResult),
    Waits(String),
}

/// What a turn of calls left behind: whether the session stopped to wait for a
/// person.
struct Recorded {
    waiting: bool,
}

/// The scope a turn of calls runs in: the execution's session and workspace,
/// plus the tool output cap resolved from the settings rows once per
/// execution. Grouped so the cap travels with the execution and the
/// call-running functions stay small.
struct CallScope<'a> {
    state: &'a AppState,
    session: &'a Session,
    tenant_id: Uuid,
    session_id: Uuid,
    execution_id: Uuid,
    tool_output_chars: usize,
}

/// Runs the calls of a turn and records them with the assistant entry that asked
/// for them. Returns whether the session is now waiting for a person, in which
/// case it is finished for this execution.
async fn record_calls(
    scope: &CallScope<'_>,
    entry: Entry,
    calls: &[ChatToolCall],
) -> AppResult<Recorded> {
    let outcomes = run_calls(scope, calls).await?;
    if let [(_, Ran::Waits(question))] = outcomes.as_slice() {
        super::wait_for_a_person(
            scope.state,
            scope.tenant_id,
            scope.session_id,
            entry,
            question,
        )
        .await?;
        return Ok(Recorded { waiting: true });
    }

    let mut entries = Vec::with_capacity(outcomes.len() + 1);
    entries.push(entry);
    for (tool_call, outcome) in outcomes {
        let result = match outcome {
            Ran::Result(result) | Ran::Published(result) => result,
            Ran::Waits(_) => ToolResult::error(
                "a call that waits for a person must be the only call of the turn",
            ),
        };
        entries.push(Entry::Tool {
            id: Uuid::new_v4(),
            at: Utc::now(),
            call_id: tool_call.id,
            name: tool_call.name,
            content: result.content,
            is_error: result.is_error,
        });
    }
    commit_and_drain(scope.state, scope.tenant_id, scope.session_id, entries).await?;
    Ok(Recorded { waiting: false })
}

/// Runs the calls of one turn, in the order the model made them, and logs each
/// one without ever logging its arguments nor its content. `None` marks a call
/// left open for a person.
async fn run_calls(
    scope: &CallScope<'_>,
    calls: &[ChatToolCall],
) -> AppResult<Vec<(ToolCall, Ran)>> {
    let mut outcomes = Vec::with_capacity(calls.len());
    for call in calls {
        let context = ToolContext {
            state: scope.state,
            session: scope.session,
            tenant_id: scope.tenant_id,
            execution_id: scope.execution_id,
            tool_output_chars: scope.tool_output_chars,
        };
        let tool_call = tool_call_of(call);
        log_event(
            scope.state,
            scope.session,
            "tool",
            "call",
            serde_json::json!({ "name": tool_call.name }),
        )
        .await?;
        let started = Instant::now();
        match tools::dispatch(&context, &tool_call).await {
            Outcome::Result(result) => {
                log_event(
                    scope.state,
                    scope.session,
                    "tool",
                    "result",
                    serde_json::json!({
                        "name": tool_call.name,
                        "duration_ms": elapsed_ms(started),
                        "is_error": result.is_error,
                    }),
                )
                .await?;
                outcomes.push((tool_call, Ran::Result(result)));
            }
            Outcome::Waits(question) => outcomes.push((tool_call, Ran::Waits(question))),
            Outcome::Published(result) => {
                log_event(
                    scope.state,
                    scope.session,
                    "tool",
                    "result",
                    serde_json::json!({
                        "name": tool_call.name,
                        "duration_ms": elapsed_ms(started),
                        "is_error": false,
                    }),
                )
                .await?;
                outcomes.push((tool_call, Ran::Published(result)));
            }
        }
    }
    Ok(outcomes)
}

/// Buffers the text of a streaming answer and emits it to the channel room in
/// batches, through the database ([`crate::notify`], D8): a worker-originated
/// delta reaches the api's rooms in a split deployment.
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

    async fn flush(&mut self) {
        if self.buffer.is_empty() {
            return;
        }
        let delta = std::mem::take(&mut self.buffer);
        let Some(channel_id) = self.channel_id else {
            return;
        };
        crate::notify::emit_session_delta(
            self.state,
            channel_id,
            self.session_id,
            self.agent_id,
            &delta,
        )
        .await;
    }
}

async fn load_agent(state: &AppState, tenant_id: Uuid, agent_id: Uuid) -> AppResult<Agent> {
    sqlx::query_as!(
        Agent,
        r#"SELECT id, tenant_id, name, mission, status, created_at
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

/// The model family of one execution, resolved once from the settings rows over
/// the session's chain (docs/design-model-plugging.md): the coherent pair
/// `agent.model` + `agent.key`, plus the optional fallback model.
struct ModelFamily {
    model: String,
    key_id: Uuid,
    fallback_model: Option<String>,
}

/// The cascade chain of a session: its origin channel, that channel's category,
/// the executing agent. No workflow or step rung yet (D1).
async fn session_chain(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    session: &Session,
) -> AppResult<Chain> {
    let category_id = match session.channel_id {
        Some(channel_id) => sqlx::query_scalar!(
            r#"SELECT parent_id FROM channels WHERE tenant_id = $1 AND id = $2"#,
            tenant_id,
            channel_id
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::Database)?
        .flatten(),
        None => None,
    };
    Ok(Chain {
        category_id,
        channel_id: session.channel_id,
        agent_id: Some(session.agent_id),
        workflow_id: None,
        step_key: None,
    })
}

/// Resolves the model family of the session. `Unset`, or a hand-edited row of
/// the wrong shape, is an explicit error (`model.unset`), never a silent
/// provider default (D2).
async fn resolve_model_family(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
) -> AppResult<ModelFamily> {
    let mut conn = state.pool.acquire().await.map_err(AppError::Database)?;
    let chain = session_chain(&mut conn, tenant_id, session).await?;
    let rows = crate::settings::load_model_family_rows(&mut conn, tenant_id).await?;
    let resolved = resolve_model(&rows, &chain);
    let (Some(model), Some(key_id)) = (resolved.model, resolved.key_id) else {
        return Err(AppError::coded(
            ErrorCode::ModelUnset,
            422,
            "no model configured for this agent: set agent.key then agent.model at the agent level",
        ));
    };
    Ok(ModelFamily {
        model,
        key_id,
        fallback_model: resolved.fallback_model,
    })
}

/// The tool output cap of this execution, resolved once from the settings rows
/// (docs/design-settings-catalogue.md section 9): the seeded workspace default
/// unless a more specific rung of the session's chain — origin channel, its
/// category, the executing agent — overrides it. A setting change applies to
/// the next execution; the hot loop keeps its current cost.
async fn resolve_tool_output_chars(
    state: &AppState,
    tenant_id: Uuid,
    session: &Session,
) -> AppResult<usize> {
    let mut conn = state.pool.acquire().await.map_err(AppError::Database)?;
    let chain = session_chain(&mut conn, tenant_id, session).await?;
    let rows =
        crate::settings::load_key_rows(&mut conn, tenant_id, SettingKey::LimitsToolOutputChars)
            .await?;
    Ok(resolve_usize(
        &rows,
        &chain,
        SettingKey::LimitsToolOutputChars,
        FALLBACK_TOOL_OUTPUT_CHARS,
    ))
}

/// Where the session publishes, in words. Never resolved by the model: the row
/// already carries the ids, so this is context, and publishing needs no argument.
/// The author is named by her mention, `user <@uuid>` or `agent <@uuid>`: the
/// prompt goes to the provider, and no name nor email of a person may leave the
/// workspace.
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
                  m.actor_account_id AS "account?", m.actor_agent_id AS "agent?"
           FROM channels c
           JOIN messages m ON m.tenant_id = c.tenant_id AND m.id = $3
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
    let author = match (row.account, row.agent) {
        (Some(id), _) => format!("user <@{id}>"),
        (None, Some(id)) => format!("agent <@{id}>"),
        (None, None) => "someone".to_string(),
    };
    Ok(Some(format!(
        "#{channel}, thread \"{title}\" started by {author}"
    )))
}

/// First line of a message, cut at `max_chars` on a word boundary when it fits a
/// line at all: a thread is named by the first thing said in it.
pub(crate) fn first_line(body: &str, max_chars: usize) -> String {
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

    #[test]
    fn the_fallback_cap_is_the_seeded_default() {
        let default = SettingKey::LimitsToolOutputChars
            .spec()
            .default
            .and_then(|value| value.to_json().as_i64())
            .and_then(|n| usize::try_from(n).ok());
        assert_eq!(
            default,
            Some(FALLBACK_TOOL_OUTPUT_CHARS),
            "the defensive fallback drifts from the seeded default"
        );
    }
}
