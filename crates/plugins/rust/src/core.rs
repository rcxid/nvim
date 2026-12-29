//! Pure Rust runnable command formatting helpers (zero `mlua`).

/// Parsed `experimental/runnables` entry returned by `rust-analyzer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnableItem {
    pub label: String,
    pub kind: String,
    pub cargo_args: Vec<String>,
    pub extra_args: Vec<String>,
    pub workspace_root: Option<String>,
}

fn shell_quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@+".contains(&b))
    {
        return arg.to_string();
    }
    let escaped = arg.replace('\'', "'\\''");
    format!("'{escaped}'")
}

/// Format a `cargo ...` shell command line from a [`RunnableItem`].
pub fn format_cargo_command(item: &RunnableItem) -> String {
    let mut parts = vec!["cargo".to_string()];
    for arg in &item.cargo_args {
        parts.push(shell_quote(arg));
    }
    if !item.extra_args.is_empty() {
        parts.push("--".to_string());
        for arg in &item.extra_args {
            parts.push(shell_quote(arg));
        }
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_cargo_command_with_extra_args_and_quoting() {
        let item = RunnableItem {
            label: "test my_mod::it_works".into(),
            kind: "cargo".into(),
            cargo_args: vec!["test".into(), "--package".into(), "nvim_git".into()],
            extra_args: vec!["my mod::it_works".into(), "--exact".into()],
            workspace_root: None,
        };
        assert_eq!(
            format_cargo_command(&item),
            "cargo test --package nvim_git -- 'my mod::it_works' --exact"
        );
    }
}
