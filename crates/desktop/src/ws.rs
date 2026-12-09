//! WebSocket client: connects to `/api/v1/ws?token=...` on the tokio runtime
//! with retry + backoff, forwards server `WsEvent`s to the UI through a channel,
//! and accepts `WsCommand`s (subscribe/unsubscribe) from the UI. Active
//! subscriptions are kept in a shared set so they are restored after a
//! reconnection.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use shared::types::{WsCommand, WsEvent};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

const MAX_ATTEMPTS: u32 = 8;

/// Shared set of subscribed channel ids, restored on every (re)connection.
pub(crate) type Subscriptions = Arc<Mutex<HashSet<Uuid>>>;

/// Spawns the WS connection on `rt`. Returns the command sender and the event
/// receiver.
pub(crate) fn spawn_ws(
    base_url: &str,
    token: &str,
    rt: &Arc<tokio::runtime::Runtime>,
    subscriptions: Subscriptions,
) -> (
    mpsc::UnboundedSender<WsCommand>,
    mpsc::UnboundedReceiver<WsEvent>,
) {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<WsCommand>();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel::<WsEvent>();
    let ws_url = format!(
        "{}/api/v1/ws?token={}",
        base_url
            .replace("http://", "ws://")
            .replace("https://", "wss://"),
        token
    );
    rt.spawn(async move {
        let mut attempt: u32 = 0;
        loop {
            match connect_async(&ws_url).await {
                Ok((mut socket, _)) => {
                    attempt = 0;
                    tracing::info!("ws connected");
                    let subs: Vec<Uuid> = match subscriptions.lock() {
                        Ok(s) => s.iter().copied().collect(),
                        Err(_) => Vec::new(),
                    };
                    for channel_id in subs {
                        let cmd = serde_json::to_string(&WsCommand::Subscribe { channel_id }).unwrap_or_default();
                        if socket.send(Message::Text(cmd)).await.is_err() {
                            break;
                        }
                    }
                    let mut done = false;
                    loop {
                        tokio::select! {
                            cmd = cmd_rx.recv() => match cmd {
                                None => { done = true; break; }
                                Some(cmd) => {
                                    if let Ok(text) = serde_json::to_string(&cmd) {
                                        match &cmd {
                                            WsCommand::Subscribe { channel_id } => {
                                                if let Ok(mut subs) = subscriptions.lock() { subs.insert(*channel_id); }
                                            }
                                            WsCommand::Unsubscribe { channel_id } => {
                                                if let Ok(mut subs) = subscriptions.lock() { subs.remove(channel_id); }
                                            }
                                        }
                                        if socket.send(Message::Text(text)).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            },
                            msg = socket.next() => match msg {
                                None | Some(Err(_)) => break,
                                Some(Ok(Message::Text(text))) => {
                                    if let Ok(event) = serde_json::from_str::<WsEvent>(&text) {
                                        if ev_tx.send(event).is_err() {
                                            done = true;
                                            break;
                                        }
                                    }
                                }
                                Some(Ok(_)) => {}
                            },
                        }
                    }
                    if done {
                        break;
                    }
                    tracing::warn!("ws connection lost, reconnecting");
                }
                Err(e) => {
                    attempt += 1;
                    if attempt >= MAX_ATTEMPTS {
                        tracing::warn!(error = %e, "ws connect failed, giving up");
                        break;
                    }
                    tracing::warn!(error = %e, attempt, "ws connect failed, retrying");
                    tokio::time::sleep(Duration::from_secs(1 << attempt.min(5))).await;
                }
            }
        }
        tracing::debug!("ws task ended");
    });
    (cmd_tx, ev_rx)
}
