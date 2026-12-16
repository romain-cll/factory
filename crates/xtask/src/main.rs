//! In-house tasks of the monorepo, invoked via `cargo xtask <command>`.
//!
//! - `cargo xtask check`         : fmt --check + clippy -D warnings + no-comments + nextest (local CI)
//! - `cargo xtask lint-comments` : only the anti-comment linter

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

mod english_only;
mod module_isolation;
mod no_comments;
mod provider_isolation;
mod tool_isolation;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map_or("check", String::as_str);

    match cmd {
        "lint-comments" => match no_comments::run(&workspace_root()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(n) => {
                eprintln!("{n} forbidden comment(s) — only /// and //! are allowed");
                ExitCode::FAILURE
            }
        },
        "check" => run_check(),
        other => {
            eprintln!("usage: cargo xtask [check|lint-comments]  (received: {other})");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    let cwd = match env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("unreadable cwd: {e}");
            return PathBuf::from(".");
        }
    };
    let mut dir = cwd;
    loop {
        if dir.join("Cargo.toml").exists() && dir.join("crates").is_dir() {
            return dir;
        }
        if !dir.pop() {
            return PathBuf::from(".");
        }
    }
}

fn run(cmd: &str, args: &[&str]) -> bool {
    match std::process::Command::new(cmd).args(args).status() {
        Ok(s) if s.success() => true,
        _ => {
            eprintln!("FAILED: {cmd} {}", args.join(" "));
            false
        }
    }
}

fn run_check() -> ExitCode {
    let root = workspace_root();
    let mut ok = true;

    ok &= run("cargo", &["fmt", "--all", "--check"]);

    ok &= run(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    );
    if no_comments::run(&root).is_err() {
        ok = false;
    }
    if module_isolation::run(&root).is_err() {
        ok = false;
    }
    if provider_isolation::run(&root).is_err() {
        ok = false;
    }
    if tool_isolation::run(&root).is_err() {
        ok = false;
    }
    if english_only::run(&root).is_err() {
        ok = false;
    }
    ok &= run(
        "cargo",
        &["nextest", "run", "-p", "shared", "-p", "api", "-p", "xtask"],
    );

    if ok {
        println!("xtask check: OK (fmt + clippy -D warnings + no-comments + module-isolation + provider-isolation + tool-isolation + english-only + nextest shared/api/xtask)");
        ExitCode::SUCCESS
    } else {
        eprintln!("xtask check: FAILED");
        ExitCode::FAILURE
    }
}

pub fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| {
                n == "target"
                    || n == ".git"
                    || n == ".vibe"
                    || n == "reference"
                    || n == "node_modules"
                    || n == "out"
                    || n == "dist"
            }) {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}
