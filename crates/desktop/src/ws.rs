//! WebSocket client: connects to `/api/v1/ws?token=...` on the tokio runtime,
//! forwards server `WsEvent`s to the UI through a channel, and accepts
//! `WsCommand`s (subscribe/unsubscribe) from the UI.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use shared::types::{WsCommand, WsEvent};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// Spawns the WS connection on `rt`. Returns the command sender; received
/// events land in `events_rx`.
pub(crate) fn spawn_ws(
    base_url: &str,
    token: &str,
    rt: &Arc<tokio::runtime::Runtime>,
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
        let Ok((mut socket, _)) = connect_async(&ws_url).await else {
            tracing::warn!("ws connect failed");
            return;
        };
        loop {
            tokio::select! {
                cmd = cmd_rx.recv() => match cmd {
                    None => break,
                    Some(cmd) => {
                        let Ok(text) = serde_json::to_string(&cmd) else {
                            continue;
                        };
                        if socket.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                },
                msg = socket.next() => match msg {
                    None | Some(Err(_)) => break,
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(event) = serde_json::from_str::<WsEvent>(&text) {
                            if ev_tx.send(event).is_err() {
                                break;
                            }
                        }
                    }
                    Some(Ok(_)) => {}
                },
            }
        }
        tracing::debug!("ws closed");
    });
    (cmd_tx, ev_rx)
}
