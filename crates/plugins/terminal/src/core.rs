//! Pure shell resolution and multi-instance terminal state (zero `mlua` dependency).

/// Display mode for a terminal window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TermMode {
    #[default]
    Float,
    Bottom,
}

impl TermMode {
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("bottom") {
            Self::Bottom
        } else {
            Self::Float
        }
    }
}

/// Resolve the shell executable to launch.
/// Priority: non-empty configured shell > Neovim `&shell` > OS fallback.
pub fn resolve_shell(configured: &str, nvim_shell: &str, is_windows: bool) -> String {
    let cfg = configured.trim();
    if !cfg.is_empty() {
        return cfg.to_string();
    }
    let sys = nvim_shell.trim();
    if !sys.is_empty() {
        return sys.to_string();
    }
    if is_windows {
        "cmd.exe".to_string()
    } else {
        "/bin/sh".to_string()
    }
}

/// Short display name for a shell path (e.g. `/bin/zsh` -> `zsh`).
pub fn shell_label(shell: &str) -> String {
    let trimmed = shell.trim();
    let tail = trimmed
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(trimmed);
    tail.strip_suffix(".exe").unwrap_or(tail).to_string()
}

/// Metadata for a single live terminal instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermInstance {
    pub id: u64,
    pub name: String,
    pub buf: i64,
    pub shell: String,
    pub cwd: String,
}

/// Pure multi-instance registry managing active selection and cycling.
#[derive(Debug, Clone, Default)]
pub struct TermManager {
    next_id: u64,
    instances: Vec<TermInstance>,
    active_id: Option<u64>,
}

impl TermManager {
    pub fn add(&mut self, buf: i64, shell: String, cwd: String) -> TermInstance {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        let instance = TermInstance {
            id,
            name: format!("term-{id}"),
            buf,
            shell,
            cwd,
        };
        self.instances.push(instance.clone());
        self.active_id = Some(id);
        instance
    }

    pub fn instances(&self) -> &[TermInstance] {
        &self.instances
    }

    pub fn active(&self) -> Option<&TermInstance> {
        let id = self.active_id?;
        self.instances.iter().find(|t| t.id == id)
    }

    pub fn active_index(&self) -> Option<usize> {
        let id = self.active_id?;
        self.instances.iter().position(|t| t.id == id)
    }

    pub fn set_active(&mut self, id: u64) -> Option<TermInstance> {
        let found = self.instances.iter().find(|t| t.id == id).cloned()?;
        self.active_id = Some(id);
        Some(found)
    }

    pub fn remove_by_id(&mut self, id: u64) -> Option<TermInstance> {
        let idx = self.instances.iter().position(|t| t.id == id)?;
        let removed = self.instances.remove(idx);
        if self.active_id == Some(id) {
            self.active_id = if self.instances.is_empty() {
                None
            } else {
                let next_idx = idx.min(self.instances.len() - 1);
                Some(self.instances[next_idx].id)
            };
        }
        Some(removed)
    }

    pub fn remove_by_buf(&mut self, buf: i64) -> Option<TermInstance> {
        let id = self.instances.iter().find(|t| t.buf == buf)?.id;
        self.remove_by_id(id)
    }

    pub fn cycle(&mut self, delta: isize) -> Option<TermInstance> {
        let len = self.instances.len();
        if len == 0 {
            return None;
        }
        let current = self.active_index().unwrap_or(0);
        let step = delta.unsigned_abs() % len;
        let next_idx = if delta >= 0 {
            (current + step) % len
        } else {
            (current + len - step) % len
        };
        let next = self.instances[next_idx].clone();
        self.active_id = Some(next.id);
        Some(next)
    }

    pub fn clear(&mut self) -> Vec<TermInstance> {
        self.active_id = None;
        std::mem::take(&mut self.instances)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_shell_respects_priority_and_os_fallback() {
        assert_eq!(resolve_shell("/bin/fish", "/bin/zsh", false), "/bin/fish");
        assert_eq!(resolve_shell("   ", "/bin/zsh", false), "/bin/zsh");
        assert_eq!(resolve_shell("", "", false), "/bin/sh");
        assert_eq!(resolve_shell("", "", true), "cmd.exe");
    }

    #[test]
    fn shell_label_extracts_basename() {
        assert_eq!(shell_label("/bin/zsh"), "zsh");
        assert_eq!(shell_label(r"C:\Windows\System32\pwsh.exe"), "pwsh");
        assert_eq!(shell_label("fish"), "fish");
    }

    #[test]
    fn manager_adds_cycles_and_removes_instances() {
        let mut mgr = TermManager::default();
        let t1 = mgr.add(10, "/bin/zsh".into(), "/a".into());
        let t2 = mgr.add(20, "/bin/zsh".into(), "/b".into());
        let t3 = mgr.add(30, "/bin/zsh".into(), "/c".into());

        assert_eq!(mgr.active().map(|t| t.id), Some(t3.id));
        assert_eq!(mgr.cycle(1).map(|t| t.id), Some(t1.id));
        assert_eq!(mgr.cycle(-1).map(|t| t.id), Some(t3.id));

        let removed = mgr.remove_by_id(t3.id);
        assert_eq!(removed.map(|t| t.buf), Some(30));
        assert_eq!(mgr.active().map(|t| t.id), Some(t2.id));

        mgr.remove_by_buf(20);
        assert_eq!(mgr.active().map(|t| t.id), Some(t1.id));

        let drained = mgr.clear();
        assert_eq!(drained.len(), 1);
        assert!(mgr.active().is_none());
    }
}
