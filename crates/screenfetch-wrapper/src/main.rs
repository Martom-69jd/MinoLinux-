// SPDX-License-Identifier: MIT
//! MinoLinux wrapper: runs the real screenfetch with the MinoLinux logo.
//! Pass your own -a PATH to use a different logo.

use std::os::unix::process::CommandExt;
use std::process::Command;

fn main() {
    let real = mino_common::getenv("MINO_SCREENFETCH", "/usr/bin/screenfetch");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let own_logo = args.iter().any(|a| a == "-a");
    if !own_logo {
        args.splice(
            0..0,
            [
                "-a".to_string(),
                "/usr/share/mino/logo.screenfetch".to_string(),
            ],
        );
    }
    let err = Command::new(&real).args(&args).exec();
    eprintln!("screenfetch: could not start {real}: {err}");
    std::process::exit(1);
}
