// SPDX-License-Identifier: MIT
//! mino-session-setup: first-login setup of the Openbox session, called from the compiled
//! ~/.xinitrc (see the mino-xinit crate).
//! Every step runs only if its target file is missing, so your own changes are never overwritten.
//!   1. ~/.config/openbox/menu.xml    right-click menu: terminal, files, web, editor
//!   2. ~/.config/openbox/rc.xml      the system default plus our keys (the default Super+E, Konqueror,
//!                                    is replaced): Ctrl+Alt+T / Super+Enter terminal, Super+E files,
//!                                    Super+B Firefox
//!   3. ~/.config/kitty/kitty.conf    small kitty settings for old hardware
//!   4. Nautilus becomes the default handler for folders

use mino_common as mc;
use std::path::{Path, PathBuf};

const TEMPLATES: &str = "/usr/share/mino/templates";

fn config_dir() -> PathBuf {
    let base = mc::getenv("XDG_CONFIG_HOME", "");
    if !base.is_empty() {
        PathBuf::from(base)
    } else {
        PathBuf::from(mc::getenv("HOME", "")).join(".config")
    }
}

/// Copy a template into the user's config when the target does not exist yet.
fn install_template(src: &Path, dst: &Path) {
    if !mc::is_file(dst) && mc::is_file(src) {
        let _ = mc::mkdir_parent(dst);
        let _ = std::fs::copy(src, dst);
    }
}

fn setup_rc_xml(cfg: &Path) {
    let rc = cfg.join("openbox/rc.xml");
    let sys = mc::getenv("MINO_OPENBOX_RC", "/etc/xdg/openbox/rc.xml");
    let snippet_path = Path::new(TEMPLATES).join("openbox/keybinds.xml");
    let Some(mut snippet) = mc::read_to_string(snippet_path) else {
        return;
    };
    if mc::is_file(&rc) || !mc::is_file(&sys) {
        return;
    }
    while snippet.ends_with('\n') {
        snippet.pop();
    }
    let Some((lines, final_nl)) = mc::read_lines(&sys) else {
        return;
    };

    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut skip = false;
    let mut done = false;
    for line in lines {
        if skip {
            if line.contains("</keybind>") {
                skip = false;
            }
        } else if line.contains("<keybind key=\"W-e\">") {
            skip = true;
        } else {
            if !done && line.contains("</keyboard>") {
                out.push(snippet.clone());
                done = true;
            }
            out.push(line);
        }
    }

    let _ = mc::mkdir_parent(&rc);
    let pid = std::process::id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let tmp = cfg.join(format!("openbox/rc.xml.new.{now}{pid}"));
    if mc::write_lines(&tmp, &out, final_nl).is_err() {
        return;
    }
    let valid = !mc::have("xmllint")
        || mc::run_quiet("xmllint", &["--noout", tmp.to_str().unwrap_or("")]).0;
    if valid {
        let _ = std::fs::rename(&tmp, &rc);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn main() {
    let cfg = config_dir();

    // 1. menu
    install_template(
        &Path::new(TEMPLATES).join("openbox/menu.xml"),
        &cfg.join("openbox/menu.xml"),
    );

    // 2. rc.xml: the system default with the default Super+E block removed and our keys added
    //    before </keyboard>
    setup_rc_xml(&cfg);

    // 3. kitty
    install_template(
        &Path::new(TEMPLATES).join("kitty/kitty.conf"),
        &cfg.join("kitty/kitty.conf"),
    );

    // 4. Nautilus as the default folder handler (unless the user already chose one)
    let mimeapps = mc::read_to_string(cfg.join("mimeapps.list")).unwrap_or_default();
    if mc::is_file("/usr/share/applications/org.gnome.Nautilus.desktop")
        && mc::have("xdg-mime")
        && !mimeapps.contains("inode/directory")
    {
        let _ = mc::run(
            "xdg-mime",
            &["default", "org.gnome.Nautilus.desktop", "inode/directory"],
        );
    }
}
