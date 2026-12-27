//! Pure data contract for `agent` messages and streaming backend events (zero `mlua`).

/// Author role for a single turn in the Agent transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRole {
    User,
    Assistant,
    System,
}

impl AgentRole {
    pub const fn heading(self) -> &'static str {
        match self {
            Self::User => "## You",
            Self::Assistant => "## Agent",
            Self::System => "## System",
        }
    }
}

/// Single conversation message kept in memory for rendering and replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMessage {
    pub role: AgentRole,
    pub content: String,
}

impl AgentMessage {
    pub fn new(role: AgentRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

/// Streaming events emitted by any `agent` backend worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    Delta(String),
    Done,
    Cancelled,
    Error(String),
}

/// Render conversation history and optional streaming tail into Markdown lines.
pub fn render_transcript(
    messages: &[AgentMessage],
    status: &str,
    backend_label: &str,
) -> Vec<String> {
    let mut lines = vec![
        format!("# Agent ({backend_label})"),
        format!("_Status: {status}_"),
        String::new(),
    ];

    if messages.is_empty() {
        lines.push("No messages yet. Run `:NvimCoreAgentAsk <prompt>` to start.".to_string());
        lines.push(String::new());
        lines.push("Keys in this panel: `a` ask  `s` stop  `c` clear  `q` close".to_string());
        return lines;
    }

    for msg in messages {
        lines.push(msg.role.heading().to_string());
        lines.push(String::new());
        if msg.content.is_empty() {
            lines.push("…".to_string());
        } else {
            for line in msg.content.split('\n') {
                lines.push(line.to_string());
            }
        }
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_transcript_formats_empty_and_populated_states() {
        let empty = render_transcript(&[], "idle", "cli: codex");
        assert!(empty.iter().any(|l| l.contains("No messages yet")));

        let msgs = vec![
            AgentMessage::new(AgentRole::User, "explain this"),
            AgentMessage::new(AgentRole::Assistant, "line1\nline2"),
        ];
        let out = render_transcript(&msgs, "thinking", "cli: codex");
        assert!(out.iter().any(|l| l == "## You"));
        assert!(out.iter().any(|l| l == "## Agent"));
        assert!(out.iter().any(|l| l == "line2"));
    }
}
