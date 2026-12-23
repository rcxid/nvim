//! Pure-Rust local Tree-sitter parser installer using `git clone --depth 1` and system `cc`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};

use crate::registry::ParserSpec;

/// Summary returned after installing a parser and its highlight queries.
#[derive(Debug, Clone)]
pub struct InstallResult {
    pub lang: &'static str,
    pub parser_path: PathBuf,
    pub query_count: usize,
}

fn build_cc_args(src_dir: &Path, sources: &[PathBuf], output: &Path) -> Vec<String> {
    let mut args = vec![
        "-O2".to_string(),
        "-shared".to_string(),
        "-fPIC".to_string(),
    ];
    if cfg!(target_os = "macos") {
        args.push("-undefined".to_string());
        args.push("dynamic_lookup".to_string());
    }
    args.push("-I".to_string());
    args.push(src_dir.to_string_lossy().to_string());
    for src in sources {
        args.push(src.to_string_lossy().to_string());
    }
    args.push("-o".to_string());
    args.push(output.to_string_lossy().to_string());
    args
}

fn copy_query_files(src_queries: &Path, dst_queries: &Path) -> Result<usize> {
    if !src_queries.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(dst_queries)
        .with_context(|| format!("failed to create query dir {}", dst_queries.display()))?;

    let mut copied = 0usize;
    let entries = fs::read_dir(src_queries)
        .with_context(|| format!("failed to read query dir {}", src_queries.display()))?;
    for entry in entries {
        let entry = entry.context("failed to read query directory entry")?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("scm") {
            if let Some(name) = path.file_name() {
                let target = dst_queries.join(name);
                fs::copy(&path, &target).with_context(|| {
                    format!(
                        "failed to copy query file {} to {}",
                        path.display(),
                        target.display()
                    )
                })?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

fn run_cmd(program: &str, args: &[String]) -> Result<()> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("failed to execute `{program}`"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        if msg.is_empty() {
            bail!("`{program}` exited with status {}", output.status);
        }
        bail!("`{program}` failed: {msg}");
    }
    Ok(())
}

/// Clone, compile, and install `spec` into `<data_dir>/parser/<lang>.so` and
/// `<data_dir>/queries/<lang>/*.scm`.
pub fn install_parser(spec: &ParserSpec, data_dir: &Path) -> Result<InstallResult> {
    let tmp_dir =
        std::env::temp_dir().join(format!("nvim_core_ts_{}_{}", spec.lang, std::process::id()));
    if tmp_dir.exists() {
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    let result = install_into(&tmp_dir, spec, data_dir);
    let _ = fs::remove_dir_all(&tmp_dir);
    result
}

fn install_into(tmp_dir: &Path, spec: &ParserSpec, data_dir: &Path) -> Result<InstallResult> {
    let clone_args = vec![
        "clone".to_string(),
        "--depth".to_string(),
        "1".to_string(),
        spec.repo.to_string(),
        tmp_dir.to_string_lossy().to_string(),
    ];
    run_cmd("git", &clone_args)
        .with_context(|| format!("failed to clone {} for '{}'", spec.repo, spec.lang))?;

    let src_dir = tmp_dir.join(spec.src_dir);
    let parser_c = src_dir.join("parser.c");
    if !parser_c.is_file() {
        bail!("missing {} in cloned repository", parser_c.display());
    }

    let mut sources = vec![parser_c];
    let mut compiler = "cc";
    if spec.has_scanner {
        let scanner_c = src_dir.join("scanner.c");
        let scanner_cc = src_dir.join("scanner.cc");
        if scanner_c.is_file() {
            sources.push(scanner_c);
        } else if scanner_cc.is_file() {
            sources.push(scanner_cc);
            compiler = "c++";
        }
    }

    let parser_dir = data_dir.join("parser");
    fs::create_dir_all(&parser_dir)
        .with_context(|| format!("failed to create parser dir {}", parser_dir.display()))?;
    let parser_path = parser_dir.join(format!("{}.so", spec.lang));
    let cc_args = build_cc_args(&src_dir, &sources, &parser_path);
    run_cmd(compiler, &cc_args)
        .with_context(|| format!("failed to compile parser '{}'", spec.lang))?;

    let src_queries = tmp_dir.join(spec.queries_dir);
    let dst_queries = data_dir.join("queries").join(spec.lang);
    let query_count = copy_query_files(&src_queries, &dst_queries)?;

    Ok(InstallResult {
        lang: spec.lang,
        parser_path,
        query_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_cc_args_includes_shared_pic_and_output() {
        let args = build_cc_args(
            Path::new("/tmp/src"),
            &[PathBuf::from("/tmp/src/parser.c")],
            Path::new("/tmp/out/rust.so"),
        );
        assert!(args.contains(&"-shared".to_string()));
        assert!(args.contains(&"-fPIC".to_string()));
        assert!(args.contains(&"/tmp/src/parser.c".to_string()));
        assert!(args.contains(&"/tmp/out/rust.so".to_string()));
    }

    #[test]
    fn copy_query_files_copies_only_scm_files() -> Result<()> {
        let base =
            std::env::temp_dir().join(format!("nvim_core_ts_query_test_{}", std::process::id()));
        let src = base.join("src");
        let dst = base.join("dst");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&src)?;
        fs::write(src.join("highlights.scm"), "(identifier) @variable\n")?;
        fs::write(src.join("README.md"), "ignore me\n")?;

        let count = copy_query_files(&src, &dst)?;
        assert_eq!(count, 1);
        assert!(dst.join("highlights.scm").is_file());
        assert!(!dst.join("README.md").exists());

        let _ = fs::remove_dir_all(&base);
        Ok(())
    }
}
