//! Official CLI subprocess bridge (`CliBackend`) running on background `std::thread`s.
//!
//! Authentication, token storage, and API calls stay entirely inside the external CLI
//! (e.g. `codex` / `gemini`). This module only pipes prompts via stdin and streams stdout.

use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use crate::{backend::AgentJob, protocol::AgentEvent};

/// Parsed command executable and static arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCliCmd {
    pub program: String,
    pub args: Vec<String>,
}

/// Split a simple whitespace-delimited CLI command string into program + args.
pub fn parse_cli_command(cmd: &str) -> Option<ParsedCliCmd> {
    let mut parts = cmd.split_whitespace();
    let program = parts.next()?.to_string();
    let args = parts.map(ToString::to_string).collect();
    Some(ParsedCliCmd { program, args })
}

/// Resolve the effective CLI command for a named preset (`codex` / `gemini` / `custom`).
pub fn resolve_preset_cmd(preset: &str, custom_cmd: &str) -> String {
    match preset {
        "codex" => "codex exec -".to_string(),
        "gemini" => "gemini -p -".to_string(),
        _ => custom_cmd.trim().to_string(),
    }
}

/// Spawn `cli_cmd` in the background, send `prompt` to stdin, and stream stdout via `AgentEvent`.
pub fn spawn_cli_job(cli_cmd: &str, prompt: String, cwd: Option<String>) -> AgentJob {
    let cancelled = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let cmd_str = cli_cmd.trim().to_string();
    let cancel_flag = Arc::clone(&cancelled);
    let label = format!(
        "cli: {}",
        cmd_str.split_whitespace().next().unwrap_or("cli")
    );

    thread::spawn(move || {
        let Some(parsed) = parse_cli_command(&cmd_str) else {
            let _ = tx.send(AgentEvent::Error(
                "agent.cli_cmd is empty; configure it in :NvimCoreSettings".to_string(),
            ));
            return;
        };

        let mut command = Command::new(&parsed.program);
        command
            .args(&parsed.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = cwd.as_deref().filter(|s| !s.is_empty()) {
            command.current_dir(dir);
        }

        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(err) => {
                let _ = tx.send(AgentEvent::Error(format!(
                    "failed to spawn `{}`: {err}",
                    parsed.program
                )));
                return;
            }
        };

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt.as_bytes());
            let _ = stdin.flush();
            // Dropping stdin sends EOF so non-interactive CLIs begin responding immediately.
        }

        let stdout_handle = child.stdout.take().map(|mut stdout| {
            let tx_out = tx.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let chunk = String::from_utf8_lossy(&buf[..n]).to_string();
                            if tx_out.send(AgentEvent::Delta(chunk)).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            })
        });

        let stderr_handle = child.stderr.take().map(|mut stderr| {
            thread::spawn(move || {
                let mut text = String::new();
                let _ = stderr.read_to_string(&mut text);
                text
            })
        });

        let exit_status = loop {
            if cancel_flag.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                let _ = tx.send(AgentEvent::Cancelled);
                return;
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => thread::sleep(Duration::from_millis(40)),
                Err(err) => break Err(err),
            }
        };

        if let Some(h) = stdout_handle {
            let _ = h.join();
        }
        let stderr_text = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();

        match exit_status {
            Ok(status) if status.success() => {
                let _ = tx.send(AgentEvent::Done);
            }
            Ok(status) => {
                let msg = stderr_text.trim();
                if msg.is_empty() {
                    let _ = tx.send(AgentEvent::Error(format!(
                        "`{}` exited with status {status}",
                        parsed.program
                    )));
                } else {
                    let _ = tx.send(AgentEvent::Error(msg.to_string()));
                }
            }
            Err(err) => {
                let _ = tx.send(AgentEvent::Error(format!(
                    "failed waiting for `{}`: {err}",
                    parsed.program
                )));
            }
        }
    });

    AgentJob::new(label, rx, cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cli_command_splits_program_and_args() {
        assert_eq!(parse_cli_command("   "), None);
        let parsed = parse_cli_command("codex exec -");
        assert_eq!(
            parsed,
            Some(ParsedCliCmd {
                program: "codex".to_string(),
                args: vec!["exec".to_string(), "-".to_string()],
            })
        );
    }

    #[test]
    fn resolve_preset_cmd_maps_codex_gemini_and_custom() {
        assert_eq!(resolve_preset_cmd("codex", "my-cli"), "codex exec -");
        assert_eq!(resolve_preset_cmd("gemini", "my-cli"), "gemini -p -");
        assert_eq!(
            resolve_preset_cmd("custom", "  my-cli --flag "),
            "my-cli --flag"
        );
    }
}
