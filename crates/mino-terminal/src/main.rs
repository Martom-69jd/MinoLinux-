// SPDX-License-Identifier: MIT
//! mino-terminal: open kitty. kitty needs OpenGL 3.3, which old GPUs (for example Intel GMA
//! 3100/X4500) do not have; if kitty fails to start within a few seconds, lxterminal is opened
//! instead. A leading "-e" is accepted: kitty takes the command directly, lxterminal needs -e.
//!
//! Unlike the old shell/Lua version, the command is never built as a shell string: kitty and
//! lxterminal are started directly with an argument vector, so an argument containing spaces or
//! quotes (for example `mino-terminal -e sh -c "echo 'a b'"`) is passed through unchanged.

use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Instant;

fn main() {
    let grace = mino_common::getenv("MINO_TERMINAL_GRACE", "3")
        .parse::<u64>()
        .unwrap_or(3);

    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("-e") {
        args.remove(0);
    }

    if mino_common::have("kitty") {
        let start = Instant::now();
        match Command::new("kitty").args(&args).status() {
            Ok(status) if status.success() => std::process::exit(0),
            Ok(status) => {
                if start.elapsed().as_secs() >= grace {
                    std::process::exit(status.code().unwrap_or(1));
                }
                eprintln!(
                    "mino-terminal: kitty failed to start (status {}), using lxterminal",
                    status.code().unwrap_or(-1)
                );
            }
            Err(e) => {
                if start.elapsed().as_secs() >= grace {
                    eprintln!("mino-terminal: kitty failed to start ({e})");
                    std::process::exit(127);
                }
                eprintln!("mino-terminal: kitty failed to start ({e}), using lxterminal");
            }
        }
    }

    if !mino_common::have("lxterminal") {
        eprintln!("mino-terminal: no terminal emulator found");
        std::process::exit(1);
    }
    // The fallback is the final word, so hand the process over to it directly (like the shell's
    // `exec`) instead of waiting on a child and copying its exit code ourselves.
    let err = if args.is_empty() {
        Command::new("lxterminal").exec()
    } else {
        let mut cmd = Command::new("lxterminal");
        cmd.arg("-e");
        cmd.args(&args);
        cmd.exec()
    };
    eprintln!("mino-terminal: could not start lxterminal: {err}");
    std::process::exit(1);
}
