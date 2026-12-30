// SPDX-License-Identifier: MIT
//! mino_common: small helpers shared by the MinoLinux Rust programs.
//!
//! This is the Rust replacement for the old `mino_util.lua` module. The programs that use it talk to
//! real system tools (`parted`, `pacstrap`, `arch-chroot`, ...) via `std::process::Command` with an
//! argument vector, never by building a shell command line, so there is no shell quoting anywhere in
//! this project: a value with spaces, quotes or `$` in it cannot be misinterpreted as shell syntax.

use std::env;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The value of an environment variable, or `default` when it is unset or empty
/// (mirrors `${VAR:-default}` in the shell).
pub fn getenv(name: &str, default: &str) -> String {
    match env::var(name) {
        Ok(v) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

/// Is an environment variable set to a non-empty value? Used for simple on/off flags
/// such as `PREPARE_ONLY=1`.
pub fn getenv_flag(name: &str) -> bool {
    !getenv(name, "").is_empty()
}

/// Does `name` exist as an executable program? `name` with a `/` in it is checked directly;
/// otherwise every directory of `$PATH` is searched, exactly like a shell would, but without
/// spawning a shell or any subprocess to do it.
pub fn have(name: &str) -> bool {
    if name.contains('/') {
        return is_executable(Path::new(name));
    }
    let path = env::var("PATH").unwrap_or_default();
    env::split_paths(&path).any(|dir| is_executable(&dir.join(name)))
}

fn is_executable(p: &Path) -> bool {
    fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn is_file(p: impl AsRef<Path>) -> bool {
    fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

pub fn is_dir(p: impl AsRef<Path>) -> bool {
    fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn exists(p: impl AsRef<Path>) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn mkdir_p(p: impl AsRef<Path>) -> std::io::Result<()> {
    fs::create_dir_all(p)
}

/// Create the parent directory of `p`, like `mkdir -p "$(dirname p)"`.
pub fn mkdir_parent(p: impl AsRef<Path>) -> std::io::Result<()> {
    if let Some(parent) = p.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

pub fn read_to_string(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok()
}

pub fn write_string(p: impl AsRef<Path>, s: &str) -> std::io::Result<()> {
    let p = p.as_ref();
    mkdir_parent(p)?;
    fs::write(p, s)
}

pub fn append_string(p: impl AsRef<Path>, s: &str) -> std::io::Result<()> {
    let p = p.as_ref();
    mkdir_parent(p)?;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(p)?;
    f.write_all(s.as_bytes())
}

/// Create the file if it does not exist yet; leave it alone otherwise.
pub fn touch(p: impl AsRef<Path>) -> std::io::Result<()> {
    let p = p.as_ref();
    if !is_file(p) {
        write_string(p, "")?;
    }
    Ok(())
}

pub fn set_mode(p: impl AsRef<Path>, mode: u32) -> std::io::Result<()> {
    fs::set_permissions(p, fs::Permissions::from_mode(mode))
}

/// Read a text file as lines, reporting separately whether it ended with a trailing newline.
/// Returns `None` when the file does not exist. An existing empty file reads as zero lines.
pub fn read_lines(p: impl AsRef<Path>) -> Option<(Vec<String>, bool)> {
    let s = fs::read_to_string(p).ok()?;
    if s.is_empty() {
        return Some((Vec::new(), true));
    }
    let final_nl = s.ends_with('\n');
    let body = if final_nl { &s[..s.len() - 1] } else { &s[..] };
    Some((body.split('\n').map(|l| l.to_string()).collect(), final_nl))
}

pub fn write_lines(p: impl AsRef<Path>, lines: &[String], final_nl: bool) -> std::io::Result<()> {
    let mut s = lines.join("\n");
    if !lines.is_empty() && final_nl {
        s.push('\n');
    }
    write_string(p, &s)
}

/// Apply `f` to every line of a file that exists; write it back only if something changed.
/// Returns `true` when the file existed (whether or not it changed).
pub fn edit_lines(p: impl AsRef<Path>, mut f: impl FnMut(&str) -> String) -> std::io::Result<bool> {
    let p = p.as_ref();
    let Some((mut lines, final_nl)) = read_lines(p) else {
        return Ok(false);
    };
    let mut changed = false;
    for line in lines.iter_mut() {
        let n = f(line);
        if n != *line {
            *line = n;
            changed = true;
        }
    }
    if changed {
        write_lines(p, &lines, final_nl)?;
    }
    Ok(true)
}

pub fn starts_with(s: &str, prefix: &str) -> bool {
    s.starts_with(prefix)
}

/// Package names from a list file: `#` comments and blank lines removed, like the shell's
/// `sed -E 's/#.*//; /^[[:space:]]*$/d'`.
pub fn package_list(p: impl AsRef<Path>) -> Vec<String> {
    let Some((lines, _)) = read_lines(p) else {
        return Vec::new();
    };
    lines
        .into_iter()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Files below the given directories, sorted, missing directories ignored. A small native
/// stand-in for `find DIR -type f | sort`.
pub fn find_files(dirs: &[&Path]) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                walk(&path, out);
            } else if ft.is_file() {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        walk(d, &mut out);
    }
    out.sort();
    out
}

/// Recursively copy `src` into `dst`, in the same spirit as `cp -a`: directories are recreated,
/// symlinks are recreated as symlinks (never followed), regular files are copied with their
/// permission bits. Ownership (uid/gid) is not touched: the caller only ever needs this while
/// running as root, where the copy is owned by root either way.
pub fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        if exists(dst) {
            fs::remove_file(dst).ok();
        }
        std::os::unix::fs::symlink(target, dst)?;
    } else if ft.is_dir() {
        fs::create_dir_all(dst)?;
        fs::set_permissions(dst, meta.permissions())?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        // Like `cp --remove-destination`: never write through an existing symlink at dst.
        if fs::symlink_metadata(dst)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            fs::remove_file(dst)?;
        }
        fs::copy(src, dst)?;
        fs::set_permissions(dst, meta.permissions())?;
    }
    Ok(())
}

/// Copy a single file, creating its parent directory and setting its mode, like
/// `install -D -m MODE src dst`, without spawning the `install` program.
pub fn install_file(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
    mode: u32,
) -> std::io::Result<()> {
    let dst = dst.as_ref();
    mkdir_parent(dst)?;
    fs::copy(src, dst)?;
    set_mode(dst, mode)
}

/// Run a program (given directly as `argv`, never through a shell) and wait for it.
/// Returns `(success, code)`; a process killed by a signal reports `128 + signal`, matching the
/// usual shell convention, and a program that could not even be started reports `127`, as a shell
/// reports "command not found".
pub fn run(cmd: &str, args: &[&str]) -> (bool, i32) {
    match Command::new(cmd).args(args).status() {
        Ok(status) => status_code(status),
        Err(_) => (false, 127),
    }
}

/// Like [`run`], but with the child's stdout and stderr silenced (`> /dev/null 2>&1`).
pub fn run_quiet(cmd: &str, args: &[&str]) -> (bool, i32) {
    match Command::new(cmd)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => status_code(status),
        Err(_) => (false, 127),
    }
}

fn status_code(status: std::process::ExitStatus) -> (bool, i32) {
    match status.code() {
        Some(code) => (status.success(), code),
        None => (false, 128 + status.signal().unwrap_or(0)),
    }
}

/// Run a program and capture its standard output as text, trailing newlines removed.
pub fn capture(cmd: &str, args: &[&str]) -> (String, bool) {
    match Command::new(cmd).args(args).output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            (
                text.trim_end_matches('\n').to_string(),
                out.status.success(),
            )
        }
        Err(_) => (String::new(), false),
    }
}

/// Run a program, writing `input` to its standard input (used for `chpasswd`, which must never
/// see a password on the command line or in the process list).
pub fn run_with_stdin(cmd: &str, args: &[&str], input: &str) -> (bool, i32) {
    let child = Command::new(cmd).args(args).stdin(Stdio::piped()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(_) => return (false, 127),
    };
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(input.as_bytes());
    }
    match child.wait() {
        Ok(status) => status_code(status),
        Err(_) => (false, 127),
    }
}

/// A tiny `prog: message` logger matching the wording the old shell/Lua tools used.
pub struct Logger {
    prog: &'static str,
}

pub fn logger(prog: &'static str) -> Logger {
    Logger { prog }
}

impl Logger {
    pub fn warn(&self, msg: &str) {
        eprintln!("{}: warning: {}", self.prog, msg);
    }

    /// Print an error and exit with status 1. Never returns.
    pub fn die(&self, msg: &str) -> ! {
        eprintln!("{}: {}", self.prog, msg);
        std::process::exit(1);
    }
}

/// Plain `Error: message` to stderr, then exit(1). Used by programs that are not run as an
/// interactive command with its own name in every message (mino-install, mino-build).
pub fn die(msg: impl AsRef<str>) -> ! {
    eprintln!("Error: {}", msg.as_ref());
    std::process::exit(1);
}

/// The real home directory of `user` (via `getent passwd`), falling back to `$HOME` when that
/// lookup fails (for example in a container with no such user).
pub fn home_of(user: &str) -> String {
    let (line, ok) = capture("getent", &["passwd", user]);
    if ok {
        if let Some(home) = line.split(':').nth(5) {
            if !home.is_empty() {
                return home.to_string();
            }
        }
    }
    env::var("HOME").unwrap_or_default()
}

/// Run a program and capture its raw standard output bytes, unmodified (no trailing-newline
/// trimming). Used for `genfstab`, whose output is appended to `/etc/fstab` byte for byte.
pub fn capture_raw(cmd: &str, args: &[&str]) -> (Vec<u8>, bool) {
    match Command::new(cmd).args(args).output() {
        Ok(out) => (out.stdout, out.status.success()),
        Err(_) => (Vec::new(), false),
    }
}

/// Append raw bytes to a file, creating it (and its parent directory) if needed.
pub fn append_bytes(p: impl AsRef<Path>, bytes: &[u8]) -> std::io::Result<()> {
    let p = p.as_ref();
    mkdir_parent(p)?;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(p)?;
    f.write_all(bytes)
}

/// Create (or replace) a symlink at `dst` pointing at `target`, like `ln -sf`.
pub fn symlink_force(target: impl AsRef<Path>, dst: impl AsRef<Path>) -> std::io::Result<()> {
    let dst = dst.as_ref();
    mkdir_parent(dst)?;
    if exists(dst) {
        fs::remove_file(dst)?;
    }
    std::os::unix::fs::symlink(target, dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_defaults() {
        env::remove_var("MINO_TEST_VAR");
        assert_eq!(getenv("MINO_TEST_VAR", "d"), "d");
        env::set_var("MINO_TEST_VAR", "");
        assert_eq!(getenv("MINO_TEST_VAR", "d"), "d");
        env::set_var("MINO_TEST_VAR", "x");
        assert_eq!(getenv("MINO_TEST_VAR", "d"), "x");
    }

    #[test]
    fn package_list_strips_comments_and_blanks() {
        let dir = std::env::temp_dir().join(format!("mino-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("pkgs.txt");
        write_string(&f, "# c\nfoo # x\n\n  bar\n").unwrap();
        assert_eq!(package_list(&f), vec!["foo".to_string(), "bar".to_string()]);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn read_write_lines_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mino-test2-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("u.txt");
        write_string(&f, "a\nb").unwrap();
        let (lines, nl) = read_lines(&f).unwrap();
        assert_eq!(lines, vec!["a".to_string(), "b".to_string()]);
        assert!(!nl);
        write_lines(&f, &lines, nl).unwrap();
        assert_eq!(read_to_string(&f).unwrap(), "a\nb");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn run_reports_exit_code() {
        let (ok, code) = run("sh", &["-c", "exit 3"]);
        assert!(!ok);
        assert_eq!(code, 3);
    }

    #[test]
    fn capture_trims_trailing_newlines() {
        let (out, ok) = capture("sh", &["-c", "printf 'x\\n\\n'"]);
        assert!(ok);
        assert_eq!(out, "x");
    }

    #[test]
    fn have_finds_a_real_program() {
        assert!(have("sh"));
        assert!(!have("mino-this-does-not-exist-anywhere"));
    }
}
