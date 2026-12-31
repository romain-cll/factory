//! WebSocket hub: one broadcast room per channel. Clients subscribe with
//! `{"type":"subscribe","channel_id":...}`; the server pushes `WsEvent`s
//! (new message, run status change) as JSON text frames. Auth is a JWT in
//! the `token` query param (WS handshakes cannot go through the header
//! middleware on every client).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::{
    extract::{
        ws::{WebSocket, WebSocketUpgrade},
        Query, State,
    },
    response::Response,
};
use serde::Deserialize;
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

use shared::error::AppError;
use shared::types::WsCommand;

use crate::middleware::auth::authenticate_token;
use crate::routes::AppState;

const ROOM_CAPACITY: usize = 256;

/// Broadcast rooms, one per channel id.
#[derive(Clone, Default)]
pub struct WsHub {
    rooms: Arc<Mutex<HashMap<Uuid, broadcast::Sender<String>>>>,
}

impl WsHub {
    fn room(&self, channel_id: Uuid) -> broadcast::Sender<String> {
        let mut rooms = self
            .rooms
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rooms
            .entry(channel_id)
            .or_insert_with(|| broadcast::channel(ROOM_CAPACITY).0)
            .clone()
    }

    /// Push an event to every subscriber of a channel. Lagging receivers are
    /// dropped by broadcast itself; send errors just mean "nobody listening".
    pub fn broadcast(&self, channel_id: Uuid, payload: &str) {
        let _ = self.room(channel_id).send(payload.to_string());
    }

    /// Subscribes to a channel room. Test-only: the fan-out tests listen on
    /// a room the way a WS client would.
    #[cfg(test)]
    pub(crate) fn subscribe(&self, channel_id: Uuid) -> broadcast::Receiver<String> {
        self.room(channel_id).subscribe()
    }
}

#[derive(Debug, Deserialize)]
pub struct WsAuth {
    token: String,
}

pub async fn ws_handler(
    State(state): State<AppState>,
    Query(auth): Query<WsAuth>,
    ws: WebSocketUpgrade,
) -> Result<Response, AppError> {
    let account_id = authenticate_token(&state.access_secret, &auth.token)?;
    let hub = state.ws_hub.clone();
    let tenant = crate::middleware::auth::resolve_tenant(&state.pool, account_id).await?;
    Ok(ws.on_upgrade(move |socket| handle_socket(socket, hub, account_id, tenant)))
}

async fn handle_socket(mut socket: WebSocket, hub: WsHub, account_id: Uuid, tenant_id: Uuid) {
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let mut forwarders: HashMap<Uuid, tokio::task::JoinHandle<()>> = HashMap::new();

    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) => break,
                Some(Ok(axum::extract::ws::Message::Text(text))) => {
                    let Ok(cmd) = serde_json::from_str::<WsCommand>(&text) else {
                        continue;
                    };
                    match cmd {
                        WsCommand::Subscribe { channel_id } => {
                            let mut rx = hub.room(channel_id).subscribe();
                            let out = out_tx.clone();
                            let handle = tokio::spawn(async move {
                                loop {
                                    match rx.recv().await {
                                        Ok(event) => {
                                            if out.send(event).is_err() {
                                                break;
                                            }
                                        }
                                        Err(broadcast::error::RecvError::Closed) => break,
                                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                                    }
                                }
                            });
                            forwarders.insert(channel_id, handle);
                        }
                        WsCommand::Unsubscribe { channel_id } => {
                            if let Some(handle) = forwarders.remove(&channel_id) {
                                handle.abort();
                            }
                        }
                    }
                }
                Some(Ok(_)) => {}
            },
            event = out_rx.recv() => match event {
                None => break,
                Some(text) => {
                    if socket
                        .send(axum::extract::ws::Message::Text(text.into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            },
        }
    }

    for handle in forwarders.values() {
        handle.abort();
    }
    tracing::debug!(account = %account_id, tenant = %tenant_id, "ws closed");
}

/// Serializes and broadcasts a `WsEvent` to a channel room.
pub fn push_event(hub: &WsHub, channel_id: Uuid, event: &shared::types::WsEvent) {
    match serde_json::to_string(event) {
        Ok(payload) => hub.broadcast(channel_id, &payload),
        Err(e) => tracing::error!(error = %e, "ws event serialization failed"),
    }
}
