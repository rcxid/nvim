//! Pure session filename and directory hashing helpers (zero `mlua` dependency).

/// Normalize a working directory path consistently across macOS, Linux, and Windows.
fn normalize_dir(dir: &str) -> String {
    let mut s = dir.trim().replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    // Windows drive root like "C:" -> "C:/"
    if s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1] == b':' {
        s.push('/');
    }
    s
}

/// 64-bit FNV-1a hash (deterministic across Rust versions and platforms).
fn fnv1a_64(input: &str) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Produce a readable ASCII slug for the directory basename.
fn dir_slug(normalized: &str) -> String {
    let base = normalized
        .rsplit('/')
        .find(|p| !p.is_empty())
        .unwrap_or("root");
    let mut slug = String::new();
    let mut prev_dash = false;

    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 32 {
            break;
        }
    }

    while slug.ends_with('-') {
        slug.pop();
    }

    if slug.is_empty() {
        "root".to_string()
    } else {
        slug
    }
}

/// Generate a stable, cross-platform session filename (`<slug>-<hash>.vim`) for `cwd`.
pub fn session_file_name(cwd: &str) -> String {
    let normalized = normalize_dir(cwd);
    let slug = dir_slug(&normalized);
    let hash = fnv1a_64(&normalized);
    format!("{slug}-{hash:016x}.vim")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_file_name_normalizes_separators_and_trailing_slash() {
        let a = session_file_name("/Users/vision/code/nvim/");
        let b = session_file_name("/Users/vision/code/nvim");
        let c = session_file_name(r"\Users\vision\code\nvim\");
        assert_eq!(a, b);
        assert_eq!(b, c);
        assert!(a.starts_with("nvim-"));
        assert!(a.ends_with(".vim"));
    }

    #[test]
    fn session_file_name_differs_for_different_dirs() {
        let a = session_file_name("/tmp/project-a");
        let b = session_file_name("/tmp/project-b");
        assert_ne!(a, b);
    }

    #[test]
    fn session_file_name_handles_root_and_windows_drive() {
        let root = session_file_name("/");
        assert!(root.starts_with("root-"));
        assert!(root.ends_with(".vim"));

        let win = session_file_name(r"C:\Users\dev\my app\");
        assert!(win.starts_with("my-app-"));
        assert!(win.ends_with(".vim"));
    }
}
