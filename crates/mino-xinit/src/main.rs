// SPDX-License-Identifier: MIT
//! mino-xinit: compiled replacement for ~/.xinitrc.
//!
//! `xinit` (started by `startx`) runs the client program it is given by calling `execvp()` on it
//! directly: the file does not have to be a shell script, a native ELF binary works exactly the
//! same way, so `mino-build` installs this program's compiled binary as `~/.xinitrc` itself.
//!
//! Choose the session:  SESSION=xfce startx   (default: Openbox)
//! The keyboard layout comes from /etc/X11/xorg.conf.d (see: mino-lang).

use std::os::unix::process::CommandExt;
use std::process::Command;

fn main() {
    // TERMINAL is read by programs that open a terminal for the user.
    std::env::set_var("TERMINAL", "mino-terminal");
    // GTK4 apps (Nautilus) draw with OpenGL by default, which is slow or broken on old GPUs: use
    // software rendering.
    std::env::set_var("GSK_RENDERER", "cairo");

    if let Err(e) = Command::new("mino-session-setup").status() {
        eprintln!("mino-xinit: could not run mino-session-setup: {e}");
    }

    let session = mino_common::getenv("SESSION", "openbox");
    let err = if session == "xfce" {
        Command::new("startxfce4").exec()
    } else {
        let _ = Command::new("tint2").spawn();
        let _ = Command::new("nm-applet").spawn();
        let _ = Command::new("udiskie").arg("-t").spawn();
        Command::new("openbox-session").exec()
    };
    eprintln!("mino-xinit: could not start the session: {err}");
    std::process::exit(127);
}
