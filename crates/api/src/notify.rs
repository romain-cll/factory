//! LISTEN/NOTIFY fan-out (docs/architecture-execution.md, D8 and roadmap
//! step 5): the database wakes the processes that a row alone cannot reach.
//!
//! Two channels carry everything that used to live in process memory:
//!
//! - [`STOP_CHANNEL`] carries a stop: `POST /stop` writes the guarded
//!   `cancelled` status and sends a NOTIFY with the `session_id` in the same
//!   transaction;
//!   the worker role LISTENs and aborts the local execution holding that
//!   session, because closing the open provider stream is how the provider
//!   learns that generation stops. The HTTP handler never touches process
//!   memory, so solo and split deployments run the identical code path.
//! - [`WS_CHANNEL`] carries every WebSocket event: the emitting process
//!   sends a NOTIFY, the api role LISTENs and pushes to its local rooms.
//!   Worker-originated events (`session_updated`, `session_delta`, the
//!   `message_created` of a publish) therefore reach the api's rooms in a
//!   split deployment, where the worker process has no connected clients.
//!
//! Delivery is **at most once per connection** (Postgres drops notifications
//! sent while a listener is disconnected). A missed stop still stops at the
//! next tool boundary, because the `cancelled` write is guarded and
//! authoritative; a missed WS event is recovered by the client's resync on
//! reconnect (GET). A missed notify costs latency, never correctness.
//!
//! Payloads respect the 8000-byte NOTIFY limit by construction
//! ([`PAYLOAD_LIMIT`]): `session_updated` and the message events travel as
//! small hints carrying only ids — the listener fetches the row from the
//! database, which also coalesces bursts to the latest state — and a
//! `session_delta` travels as its full frame, split into as many frames as
//! needed so each serialized frame fits the limit ([`fit_frame`]).
//!
//! Connection management: each listener runs under a supervisor that
//! reconnects with a fixed delay when the stream ends or fails, and
//! `PgListener` itself re-establishes a lost connection and re-issues the
//! LISTEN. Notifications sent during the gap are lost (at most once, above).

use std::time::Duration;

use sqlx::postgres::PgListener;
use uuid::Uuid;

use shared::error::{AppError, AppResult};
use shared::types::{Message, Session, WsEvent};

use crate::routes::AppState;

/// The channel carrying a stop. Payload: the `session_id` as text.
pub const STOP_CHANNEL: &str = "factory_stop";

/// The channel carrying every WebSocket event. Payload: a JSON
/// [`Envelope`].
pub const WS_CHANNEL: &str = "factory_ws";

/// The hard limit Postgres imposes on a NOTIFY payload, in bytes: a payload
/// of 8000 bytes or more makes `pg_notify` fail ("payload string too long"),
/// so every emitter stays strictly under it by construction.
pub const PAYLOAD_LIMIT: usize = 8000;

/// How long the supervisor waits before re-establishing a listener whose
/// stream ended or failed. A config constant (D9), not a hardcoded value in
/// the loop.
const RECONNECT_DELAY: Duration = Duration::from_secs(1);

/// What travels on [`WS_CHANNEL`]. The hint kinds carry only ids — the
/// listener fetches the row, committed before the notify is delivered — so
/// their payload stays far under [`PAYLOAD_LIMIT`] whatever the row holds. The
/// delta kind carries the full frame: streamed text is ephemeral and never
/// reaches the database, so it cannot be fetched back.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Envelope {
    SessionUpdated {
        tenant_id: Uuid,
        channel_id: Uuid,
        session_id: Uuid,
    },
    MessageCreated {
        tenant_id: Uuid,
        channel_id: Uuid,
        message_id: Uuid,
    },
    MessageUpdated {
        tenant_id: Uuid,
        channel_id: Uuid,
        message_id: Uuid,
    },
    SessionDelta {
        channel_id: Uuid,
        event: Box<WsEvent>,
    },
}

/// Sends one payload as a NOTIFY on one channel, through the pool. Fire-and-forget: a
/// failure is traced, never propagated — a missed notify costs latency, not
/// correctness (see the module doc).
async fn send(pool: &sqlx::PgPool, channel: &str, payload: &str) {
    if payload.len() >= PAYLOAD_LIMIT {
        tracing::error!(
            channel,
            bytes = payload.len(),
            "a notify payload exceeds the Postgres limit; it is dropped"
        );
        return;
    }
    if let Err(error) = sqlx::query("SELECT pg_notify($1, $2)")
        .bind(channel)
        .bind(payload)
        .execute(pool)
        .await
    {
        tracing::error!(error = %error, channel, "a notify could not be sent");
    }
}

/// Sends a stop NOTIFY inside the caller's transaction: the notification is
/// delivered only if the guarded `cancelled` write commits with it.
pub async fn send_stop(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    session_id: Uuid,
) -> AppResult<()> {
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(STOP_CHANNEL)
        .bind(session_id.to_string())
        .execute(&mut **tx)
        .await
        .map_err(AppError::Database)?;
    Ok(())
}

/// Emits the new state of a session to its channel room, through the
/// database: a hint sent on [`WS_CHANNEL`], fetched back by the api
/// role's listener. A session without a channel yet (an automatic wake) has
/// nobody to tell.
pub async fn emit_session_updated(state: &AppState, session: &Session) {
    let Some(channel_id) = session.channel_id else {
        return;
    };
    let envelope = Envelope::SessionUpdated {
        tenant_id: session.tenant_id,
        channel_id,
        session_id: session.id,
    };
    send_envelope(state, &envelope).await;
}

/// Emits a created message to its channel room, through the database.
pub async fn emit_message_created(state: &AppState, message: &Message) {
    let envelope = Envelope::MessageCreated {
        tenant_id: message.tenant_id,
        channel_id: message.channel_id,
        message_id: message.id,
    };
    send_envelope(state, &envelope).await;
}

/// Emits an updated message to its channel room, through the database.
pub async fn emit_message_updated(state: &AppState, message: &Message) {
    let envelope = Envelope::MessageUpdated {
        tenant_id: message.tenant_id,
        channel_id: message.channel_id,
        message_id: message.id,
    };
    send_envelope(state, &envelope).await;
}

/// Emits streamed text to its channel room, through the database. The frame
/// is split so every sent payload fits [`PAYLOAD_LIMIT`]; the room
/// receives one frame per chunk, in order.
pub async fn emit_session_delta(
    state: &AppState,
    channel_id: Uuid,
    session_id: Uuid,
    agent_id: Uuid,
    delta: &str,
) {
    let mut rest = delta;
    while !rest.is_empty() {
        let Some((chunk, consumed)) = fit_frame(channel_id, session_id, agent_id, rest) else {
            tracing::error!(
                %session_id,
                "a delta frame cannot fit the notify limit even alone; the rest is dropped"
            );
            return;
        };
        let envelope = Envelope::SessionDelta {
            channel_id,
            event: Box::new(WsEvent::SessionDelta {
                channel_id,
                session_id,
                agent_id,
                delta: chunk,
            }),
        };
        send_envelope(state, &envelope).await;
        rest = &rest[consumed..];
    }
}

/// Serializes an envelope and sends it as a NOTIFY. A serialization failure is traced,
/// never propagated.
async fn send_envelope(state: &AppState, envelope: &Envelope) {
    match serde_json::to_string(envelope) {
        Ok(payload) => send(&state.pool, WS_CHANNEL, &payload).await,
        Err(error) => {
            tracing::error!(error = %error, "a ws envelope is not serializable");
        }
    }
}

/// The serialized size of the delta envelope carrying `chunk`.
fn framed_len(channel_id: Uuid, session_id: Uuid, agent_id: Uuid, chunk: &str) -> Option<usize> {
    serde_json::to_string(&Envelope::SessionDelta {
        channel_id,
        event: Box::new(WsEvent::SessionDelta {
            channel_id,
            session_id,
            agent_id,
            delta: chunk.to_string(),
        }),
    })
    .ok()
    .map(|payload| payload.len())
}

/// The largest prefix of `text`, on a char boundary, whose delta envelope
/// serializes within [`PAYLOAD_LIMIT`], returned with the number of bytes
/// consumed. `None` when not even one char fits — unreachable in practice
/// (the envelope alone is a few hundred bytes) — handled by the caller
/// dropping the rest rather than panicking. The framed size grows
/// monotonically with the chunk (escaping only adds bytes), so a binary
/// search over the char boundaries finds the cut.
fn fit_frame(
    channel_id: Uuid,
    session_id: Uuid,
    agent_id: Uuid,
    text: &str,
) -> Option<(String, usize)> {
    if let Some(len) = framed_len(channel_id, session_id, agent_id, text) {
        if len < PAYLOAD_LIMIT {
            return Some((text.to_string(), text.len()));
        }
    }
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .collect();
    let fits = |index: usize| {
        framed_len(channel_id, session_id, agent_id, &text[..boundaries[index]])
            .is_some_and(|len| len < PAYLOAD_LIMIT)
    };
    let mut low = 0;
    let mut high = boundaries.len() - 1;
    while high - low > 1 {
        let mid = low.midpoint(high);
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    if low == 0 {
        return None;
    }
    Some((text[..boundaries[low]].to_string(), boundaries[low]))
}

/// The worker role's stop listener: every NOTIFY on [`STOP_CHANNEL`] signals
/// the local execution holding that session, if this process runs one. Runs
/// until the process stops; the supervisor reconnects on any failure.
pub async fn listen_stops(state: AppState) {
    supervise(STOP_CHANNEL, &state, None, handle_stop).await;
}

/// The stop listener of a test, signaling once the LISTEN is established:
/// delivery is at most once, so a test must never NOTIFY into a listener
/// that is not ready yet.
#[cfg(test)]
pub(crate) async fn listen_stops_ready(state: AppState, ready: tokio::sync::oneshot::Sender<()>) {
    supervise(STOP_CHANNEL, &state, Some(ready), handle_stop).await;
}

/// One stop notification: parse the session id and signal the local
/// execution holding it, if any.
async fn handle_stop(notification: sqlx::postgres::PgNotification, state: AppState) {
    let Ok(session_id) = notification.payload().parse::<Uuid>() else {
        tracing::warn!(
            payload = %notification.payload(),
            "a stop notification is not a session id; it is ignored"
        );
        return;
    };
    if state.aborts.signal(session_id) {
        tracing::debug!(%session_id, "a stop notification aborted the local execution");
    }
}

/// The api role's WS fan-out listener: every NOTIFY on [`WS_CHANNEL`] is
/// pushed to the local room of its channel, fetching hinted rows from the
/// database. Runs until the process stops; the supervisor reconnects on any
/// failure.
pub async fn listen_ws(state: AppState) {
    supervise(WS_CHANNEL, &state, None, handle_ws).await;
}

/// The WS listener of a test, signaling once the LISTEN is established (see
/// [`listen_stops_ready`]).
#[cfg(test)]
pub(crate) async fn listen_ws_ready(state: AppState, ready: tokio::sync::oneshot::Sender<()>) {
    supervise(WS_CHANNEL, &state, Some(ready), handle_ws).await;
}

/// One WS notification: parse the envelope and push it to its local room.
async fn handle_ws(notification: sqlx::postgres::PgNotification, state: AppState) {
    let Ok(envelope) = serde_json::from_str::<Envelope>(notification.payload()) else {
        tracing::warn!(
            payload = %notification.payload(),
            "a ws notification is not an envelope; it is ignored"
        );
        return;
    };
    dispatch(&state, envelope).await;
}

/// Pushes one received envelope to its local room, fetching the row behind a
/// hint. A row gone since the notify (archived, deleted) is traced and
/// skipped: the client resyncs on reconnect.
async fn dispatch(state: &AppState, envelope: Envelope) {
    match envelope {
        Envelope::SessionUpdated {
            tenant_id,
            channel_id,
            session_id,
        } => match crate::sessions::load(state, tenant_id, session_id).await {
            Ok(session) => crate::ws::push_event(
                &state.ws_hub,
                channel_id,
                &WsEvent::SessionUpdated {
                    channel_id,
                    session,
                },
            ),
            Err(error) => {
                tracing::warn!(error = %error, %session_id, "a hinted session could not be loaded");
            }
        },
        Envelope::MessageCreated {
            tenant_id,
            channel_id,
            message_id,
        } => push_message(state, tenant_id, channel_id, message_id, true).await,
        Envelope::MessageUpdated {
            tenant_id,
            channel_id,
            message_id,
        } => push_message(state, tenant_id, channel_id, message_id, false).await,
        Envelope::SessionDelta { channel_id, event } => {
            crate::ws::push_event(&state.ws_hub, channel_id, &event);
        }
    }
}

/// Fetches a hinted message and pushes it to its room, created or updated.
async fn push_message(
    state: &AppState,
    tenant_id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
    created: bool,
) {
    match crate::messages::load(&state.pool, tenant_id, message_id).await {
        Ok(message) => {
            let event = if created {
                WsEvent::MessageCreated {
                    channel_id,
                    message,
                }
            } else {
                WsEvent::MessageUpdated {
                    channel_id,
                    message,
                }
            };
            crate::ws::push_event(&state.ws_hub, channel_id, &event);
        }
        Err(error) => {
            tracing::warn!(error = %error, %message_id, "a hinted message could not be loaded");
        }
    }
}

/// Runs one listener under a supervisor: connect, LISTEN, dispatch every
/// notification; when the stream ends or fails, trace it, wait
/// [`RECONNECT_DELAY`] and start over. `PgListener` additionally
/// re-establishes a lost connection and re-issues the LISTEN on its own;
/// notifications sent while no connection listens are lost (at most once,
/// see the module doc). `ready` is fired once the first LISTEN is
/// established — test readiness only, `None` in a deployment.
async fn supervise<F, Fut>(
    channel: &str,
    state: &AppState,
    ready: Option<tokio::sync::oneshot::Sender<()>>,
    handle: F,
) where
    F: Fn(sqlx::postgres::PgNotification, AppState) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut ready = ready;
    loop {
        match run_listener(channel, state, &handle, &mut ready).await {
            Ok(()) => tracing::warn!(channel, "the listener stream ended; reconnecting"),
            Err(error) => {
                tracing::error!(error = %error, channel, "the listener failed; reconnecting");
            }
        }
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

/// One listening session: a dedicated connection from the pool, `LISTEN`ing on
/// `channel`, dispatching notifications until the stream ends or fails.
async fn run_listener<F, Fut>(
    channel: &str,
    state: &AppState,
    handle: &F,
    ready: &mut Option<tokio::sync::oneshot::Sender<()>>,
) -> AppResult<()>
where
    F: Fn(sqlx::postgres::PgNotification, AppState) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut listener = PgListener::connect_with(&state.pool)
        .await
        .map_err(AppError::Database)?;
    listener.listen(channel).await.map_err(AppError::Database)?;
    if let Some(signal) = ready.take() {
        let _ = signal.send(());
    }
    tracing::info!(channel, "listening for notifications");
    loop {
        match listener.recv().await {
            Ok(notification) => handle(notification, state.clone()).await,
            Err(error) => return Err(AppError::Database(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(channel_id: Uuid, session_id: Uuid, agent_id: Uuid, delta: &str) -> String {
        serde_json::to_string(&Envelope::SessionDelta {
            channel_id,
            event: Box::new(WsEvent::SessionDelta {
                channel_id,
                session_id,
                agent_id,
                delta: delta.to_string(),
            }),
        })
        .expect("a frame")
    }

    fn split_all(channel_id: Uuid, session_id: Uuid, agent_id: Uuid, text: &str) -> Vec<String> {
        let mut rest = text;
        let mut chunks = Vec::new();
        while !rest.is_empty() {
            let (chunk, consumed) =
                fit_frame(channel_id, session_id, agent_id, rest).expect("a frame");
            chunks.push(chunk);
            rest = &rest[consumed..];
        }
        chunks
    }

    #[test]
    fn a_delta_that_fits_travels_as_one_frame() {
        let channel_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let agent_id = Uuid::new_v4();
        let chunks = split_all(channel_id, session_id, agent_id, "hello world");
        assert_eq!(chunks, vec!["hello world".to_string()]);
        assert!(framed(channel_id, session_id, agent_id, &chunks[0]).len() < PAYLOAD_LIMIT);
    }

    #[test]
    fn an_overflowing_delta_is_split_into_frames_within_the_limit() {
        let channel_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let agent_id = Uuid::new_v4();
        let text = "word ".repeat(10_000);
        let chunks = split_all(channel_id, session_id, agent_id, &text);
        assert!(chunks.len() > 1, "the delta was actually split");
        for chunk in &chunks {
            assert!(
                framed(channel_id, session_id, agent_id, chunk).len() < PAYLOAD_LIMIT,
                "every frame fits the notify limit"
            );
        }
        assert_eq!(
            chunks.concat(),
            text,
            "the chunks reassemble the original text"
        );
    }

    #[test]
    fn the_split_respects_char_boundaries_and_escaping() {
        let channel_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let agent_id = Uuid::new_v4();
        let text =
            "multi-byte 界 and emoji 🚀 plus \"quoted\" \\ backslash \n newline ".repeat(2_000);
        let chunks = split_all(channel_id, session_id, agent_id, &text);
        assert!(chunks.len() > 1, "the delta was actually split");
        for chunk in &chunks {
            assert!(
                framed(channel_id, session_id, agent_id, chunk).len() < PAYLOAD_LIMIT,
                "every frame fits the notify limit, escaping included"
            );
        }
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn a_hint_stays_small_and_round_trips() {
        let tenant_id = Uuid::new_v4();
        let envelope = Envelope::SessionUpdated {
            tenant_id,
            channel_id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
        };
        let payload = serde_json::to_string(&envelope).expect("a payload");
        assert!(payload.len() < PAYLOAD_LIMIT, "a hint stays small");
        let back: Envelope = serde_json::from_str(&payload).expect("an envelope");
        match back {
            Envelope::SessionUpdated {
                tenant_id: returned,
                ..
            } => assert_eq!(returned, tenant_id),
            _ => panic!("the kind survives the round trip"),
        }
    }
}
