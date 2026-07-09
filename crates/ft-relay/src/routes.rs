use crate::session::{SessionEntry, SharedState};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    response::IntoResponse,
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::{debug, warn};

#[derive(Debug, Deserialize)]
struct WsQuery {
    role: Role,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Role {
    Sender,
    Receiver,
}

pub fn build_router(state: SharedState) -> Router {
    Router::new()
        .route("/session/:code/ws", get(session_ws_handler))
        .route("/health", get(|| async { "ok" }))
        .with_state(state)
}

async fn session_ws_handler(
    ws: WebSocketUpgrade,
    Path(code): Path<String>,
    Query(query): Query<WsQuery>,
    State(state): State<SharedState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, code, query.role))
}

async fn handle_socket(socket: WebSocket, state: SharedState, code: String, role: Role) {
    let (mut outbound, mut inbound) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    {
        let mut entry = state
            .sessions
            .entry(code.clone())
            .or_insert_with(SessionEntry::default);
        entry.last_seen = Instant::now();
        match role {
            Role::Sender => entry.sender = Some(tx.clone()),
            Role::Receiver => entry.receiver = Some(tx.clone()),
        }

        if let (Some(sender), Some(receiver)) = (&entry.sender, &entry.receiver) {
            let _ = sender.send(Message::Text(r#"{"kind":"paired"}"#.to_string()));
            let _ = receiver.send(Message::Text(r#"{"kind":"paired"}"#.to_string()));
        } else {
            let _ = tx.send(Message::Text(r#"{"kind":"waiting"}"#.to_string()));
        }
    }

    let write_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if outbound.send(msg).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = inbound.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }

        let peer = state.sessions.get(&code).and_then(|entry| match role {
            Role::Sender => entry.receiver.clone(),
            Role::Receiver => entry.sender.clone(),
        });

        if let Some(peer) = peer {
            if peer.send(msg).is_err() {
                warn!(%code, ?role, "peer channel closed");
            }
        } else {
            debug!(%code, ?role, "message dropped because peer is not connected yet");
        }
    }

    if let Some(mut entry) = state.sessions.get_mut(&code) {
        match role {
            Role::Sender => entry.sender = None,
            Role::Receiver => entry.receiver = None,
        }
        entry.last_seen = Instant::now();
        if entry.sender.is_none() && entry.receiver.is_none() {
            drop(entry);
            state.sessions.remove(&code);
        }
    }

    write_task.abort();
}
