// SPDX-License-Identifier: MIT
//! mino-files: open Nautilus. GTK4 draws with OpenGL by default, which is slow or broken on old
//! GPUs, so the software (cairo) renderer is selected. Falls back to PCManFM when Nautilus is not
//! installed.

use std::os::unix::process::CommandExt;
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if mino_common::have("nautilus") {
        let renderer = mino_common::getenv("GSK_RENDERER", "cairo");
        let err = Command::new("nautilus")
            .env("GSK_RENDERER", renderer)
            .args(&args)
            .exec();
        eprintln!("mino-files: could not start nautilus: {err}");
        std::process::exit(1);
    }
    if mino_common::have("pcmanfm") {
        let err = Command::new("pcmanfm").args(&args).exec();
        eprintln!("mino-files: could not start pcmanfm: {err}");
        std::process::exit(1);
    }
    eprintln!("mino-files: no file manager found");
    std::process::exit(1);
}
