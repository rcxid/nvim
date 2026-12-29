//! Context collection and sensitive-file filtering for `agent` prompts.

use std::path::Path;

use mlua::prelude::*;
use nvim_sdk::{nvim, panel};

/// Collected editor context attached to an outgoing Agent prompt.
#[derive(Debug, Clone, Default)]
pub struct EditorContext {
    pub path: Option<String>,
    pub filetype: String,
    pub selection: Option<String>,
    pub start_line: Option<i64>,
    pub end_line: Option<i64>,
    pub skipped_sensitive: bool,
}

/// Return `true` when `path` looks like a secret/credential file that must not be sent automatically.
pub fn is_sensitive_path(path: &str) -> bool {
    let p = Path::new(path);
    let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower == ".env"
        || lower.starts_with(".env.")
        || lower == "credentials"
        || lower == "credentials.json"
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
    {
        return true;
    }
    p.components().any(|c| {
        c.as_os_str()
            .to_str()
            .is_some_and(|s| s == ".ssh" || s == ".aws" || s == ".gnupg")
    })
}

/// Compose the final prompt sent to the backend with optional editor context.
pub fn compose_prompt(user_prompt: &str, ctx: &EditorContext) -> String {
    compose_prompt_with_history(user_prompt, ctx, &[])
}

/// Compose the final prompt including recent conversation history and optional editor context.
pub fn compose_prompt_with_history(
    user_prompt: &str,
    ctx: &EditorContext,
    history: &[crate::protocol::AgentMessage],
) -> String {
    let mut parts = Vec::new();
    let recent: Vec<&crate::protocol::AgentMessage> = history
        .iter()
        .filter(|m| !m.content.trim().is_empty())
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if !recent.is_empty() {
        parts.push("Conversation history:".to_string());
        for msg in recent {
            let role = match msg.role {
                crate::protocol::AgentRole::User => "User",
                crate::protocol::AgentRole::Assistant => "Assistant",
                crate::protocol::AgentRole::System => "System",
            };
            parts.push(format!("{role}: {}", msg.content.trim()));
        }
        parts.push(String::new());
    }
    if let Some(path) = &ctx.path {
        let mut header = format!("Context file: {path}");
        if !ctx.filetype.is_empty() {
            header.push_str(&format!(" ({})", ctx.filetype));
        }
        if let (Some(s), Some(e)) = (ctx.start_line, ctx.end_line) {
            header.push_str(&format!(" lines {s}-{e}"));
        }
        parts.push(header);
    }
    if let Some(sel) = &ctx.selection {
        let fence = ctx.filetype.as_str();
        parts.push(format!("```{fence}\n{sel}\n```"));
    }
    if !parts.is_empty() {
        parts.push(String::new());
    }
    parts.push(user_prompt.to_string());
    parts.join("\n")
}

/// Collect context from the current center editor window (optionally using a visual line range).
pub fn collect_editor_context(
    lua: &Lua,
    line_range: Option<(i64, i64)>,
) -> LuaResult<EditorContext> {
    let api = nvim::api(lua)?;
    let win = if panel::is_center_win(lua, api.get_current_win().unwrap_or(0)) {
        api.get_current_win().ok()
    } else {
        panel::find_center_win(lua).ok().flatten()
    };
    let Some(win) = win else {
        return Ok(EditorContext::default());
    };
    let buf = api.win_get_buf(win)?;
    let raw_name = api.buf_get_name(buf).unwrap_or_default();
    let filetype = api
        .get_buf_option_str(lua, buf, "filetype")
        .unwrap_or_default();

    if !raw_name.is_empty() && is_sensitive_path(&raw_name) {
        return Ok(EditorContext {
            skipped_sensitive: true,
            ..EditorContext::default()
        });
    }

    let path = if raw_name.is_empty() {
        None
    } else {
        Some(api.fnamemodify(&raw_name, ":~:.").unwrap_or(raw_name))
    };

    let (selection, start_line, end_line) = if let Some((mut l1, mut l2)) = line_range {
        if l1 > l2 {
            std::mem::swap(&mut l1, &mut l2);
        }
        let total = api.buf_line_count(buf).unwrap_or(0);
        let s = l1.max(1);
        let e = l2.min(total.max(s));
        let lines = api
            .buf_get_lines(buf, s.saturating_sub(1), e, false)
            .unwrap_or_default();
        let text = (!lines.is_empty()).then(|| lines.join("\n"));
        (text, Some(s), Some(e))
    } else {
        (None, None, None)
    };

    Ok(EditorContext {
        path,
        filetype,
        selection,
        start_line,
        end_line,
        skipped_sensitive: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_sensitive_path_blocks_common_secret_files() {
        assert!(is_sensitive_path("/repo/.env"));
        assert!(is_sensitive_path("/repo/.env.production"));
        assert!(is_sensitive_path("/home/user/.ssh/id_ed25519"));
        assert!(is_sensitive_path("/repo/certs/server.pem"));
        assert!(!is_sensitive_path("/repo/src/lib.rs"));
    }

    #[test]
    fn compose_prompt_includes_context_and_selection() {
        let ctx = EditorContext {
            path: Some("src/lib.rs".into()),
            filetype: "rust".into(),
            selection: Some("fn main() {}".into()),
            start_line: Some(1),
            end_line: Some(1),
            skipped_sensitive: false,
        };
        let out = compose_prompt("refactor this", &ctx);
        assert!(out.contains("Context file: src/lib.rs (rust) lines 1-1"));
        assert!(out.contains("```rust\nfn main() {}\n```"));
        assert!(out.ends_with("refactor this"));
    }
}
