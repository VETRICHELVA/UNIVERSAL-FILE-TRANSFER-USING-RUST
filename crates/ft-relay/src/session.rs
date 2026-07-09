use axum::extract::ws::Message;
use dashmap::DashMap;
use std::{sync::Arc, time::Instant};
use tokio::sync::mpsc;

#[derive(Clone, Default)]
pub struct SharedState {
    pub sessions: Arc<DashMap<String, SessionEntry>>,
}

#[derive(Clone)]
pub struct SessionEntry {
    pub sender: Option<mpsc::UnboundedSender<Message>>,
    pub receiver: Option<mpsc::UnboundedSender<Message>>,
    pub last_seen: Instant,
}

impl Default for SessionEntry {
    fn default() -> Self {
        Self {
            sender: None,
            receiver: None,
            last_seen: Instant::now(),
        }
    }
}
