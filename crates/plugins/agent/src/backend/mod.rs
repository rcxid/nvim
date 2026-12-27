//! Backend abstraction and active background job handle for `agent`.

pub mod cli;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::Receiver,
};

use crate::protocol::AgentEvent;

/// Running background backend request polled on Neovim's main thread.
pub struct AgentJob {
    pub label: String,
    pub rx: Receiver<AgentEvent>,
    cancelled: Arc<AtomicBool>,
}

impl AgentJob {
    pub fn new(
        label: impl Into<String>,
        rx: Receiver<AgentEvent>,
        cancelled: Arc<AtomicBool>,
    ) -> Self {
        Self {
            label: label.into(),
            rx,
            cancelled,
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}
