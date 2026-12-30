// SPDX-License-Identifier: MIT
//! mino-lang: change the language of MinoLinux. The system is English by default and this is the
//! only place where the language is changed.

use mino_common as mc;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const USAGE: &str = "\
mino-lang: change the language of MinoLinux. The system is English by default and this is the only
place where the language is changed.

  mino-lang list                  list the supported languages
  mino-lang show                  show the current settings
  mino-lang <code>                set the system-wide language (asks for sudo)
  mino-lang --user <code>         set the language for the current user only
  mino-lang --enable <code>       only generate the locale (needed before --user as a normal user)
  mino-lang --no-packages <code>  do not install application language packs

A system-wide change: enables the locale in /etc/locale.gen and runs locale-gen, writes LANG to
/etc/locale.conf, sets the console font in /etc/vconsole.conf (Cyrillic needs one), writes the X keyboard
layouts to /etc/X11/xorg.conf.d/00-keyboard.conf (Alt+Shift switches layouts) and, if Firefox is installed,
installs its language pack. Log out and back in (or reboot) to apply everything.
";

struct Lang {
    code: &'static str,
    name: &'static str,
    locale: &'static str,
    xkb: &'static str,
    font: &'static str,
    firefox_pack: &'static str,
}

const LANGS: &[Lang] = &[
    Lang {
        code: "en",
        name: "English",
        locale: "en_US.UTF-8",
        xkb: "us",
        font: "",
        firefox_pack: "",
    },
    Lang {
        code: "ru",
        name: "Russian",
        locale: "ru_RU.UTF-8",
        xkb: "us,ru",
        font: "cyr-sun16",
        firefox_pack: "firefox-i18n-ru",
    },
    Lang {
        code: "de",
        name: "German",
        locale: "de_DE.UTF-8",
        xkb: "de,us",
        font: "",
        firefox_pack: "firefox-i18n-de",
    },
    Lang {
        code: "fr",
        name: "French",
        locale: "fr_FR.UTF-8",
        xkb: "fr,us",
        font: "",
        firefox_pack: "firefox-i18n-fr",
    },
    Lang {
        code: "es",
        name: "Spanish",
        locale: "es_ES.UTF-8",
        xkb: "es,us",
        font: "",
        firefox_pack: "firefox-i18n-es-es",
    },
    Lang {
        code: "it",
        name: "Italian",
        locale: "it_IT.UTF-8",
        xkb: "it,us",
        font: "",
        firefox_pack: "firefox-i18n-it",
    },
];

fn find_lang(code: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.code == code)
}

/// Replace every `key=...` line, or append `key=value` when there was none.
fn set_kv(file: &Path, key: &str, value: &str) {
    let _ = mc::mkdir_parent(file);
    let _ = mc::touch(file);
    let prefix = format!("{key}=");
    let Some((mut lines, final_nl)) = mc::read_lines(file) else {
        return;
    };
    let mut found = false;
    for line in lines.iter_mut() {
        if line.starts_with(&prefix) {
            *line = format!("{prefix}{value}");
            found = true;
        }
    }
    if found {
        let _ = mc::write_lines(file, &lines, final_nl);
    } else {
        let _ = mc::append_string(file, &format!("{prefix}{value}\n"));
    }
}

fn remove_lines_with_prefix(file: &Path, prefix: &str) {
    let Some((lines, final_nl)) = mc::read_lines(file) else {
        return;
    };
    let out: Vec<String> = lines
        .into_iter()
        .filter(|l| !l.starts_with(prefix))
        .collect();
    let _ = mc::write_lines(file, &out, final_nl);
}

fn has_prefix_line(file: &Path, prefix: &str) -> bool {
    mc::read_lines(file)
        .map(|(lines, _)| lines.iter().any(|l| l.starts_with(prefix)))
        .unwrap_or(false)
}

fn enable_locale(root: &str, log: &mc::Logger, locale: &str) {
    let f = PathBuf::from(format!("{root}/etc/locale.gen"));
    let _ = mc::mkdir_parent(&f);
    let _ = mc::touch(&f);
    let target = format!("{locale} UTF-8");
    let Some((mut lines, final_nl)) = mc::read_lines(&f) else {
        log.die(&format!("cannot read {}", f.display()));
    };
    let active = lines.iter().any(|l| l.starts_with(&target));
    let commented = lines.iter().any(|l| {
        l.strip_prefix('#')
            .map(|r| r.trim_start().starts_with(&target))
            .unwrap_or(false)
    });
    if !active {
        if commented {
            for line in lines.iter_mut() {
                if let Some(rest) = line.strip_prefix('#') {
                    let trimmed = rest.trim_start();
                    if trimmed.starts_with(&target) {
                        *line = trimmed.to_string();
                    }
                }
            }
            let _ = mc::write_lines(&f, &lines, final_nl);
        } else {
            let _ = mc::append_string(&f, &format!("{target}\n"));
        }
    }
    if root.is_empty() {
        mc::run_quiet("locale-gen", &[]);
    }
}

fn write_keyboard(root: &str, log: &mc::Logger, xkb: &str) {
    let f = PathBuf::from(format!("{root}/etc/X11/xorg.conf.d/00-keyboard.conf"));
    if let Some(old) = mc::read_to_string(&f) {
        if !old.contains("Managed by mino-lang") {
            log.warn(&format!(
                "{} was not created by mino-lang; leaving the X keyboard layout alone",
                f.display()
            ));
            return;
        }
    }
    let _ = mc::mkdir_parent(&f);
    let mut out = vec![
        "# Managed by mino-lang".to_string(),
        "Section \"InputClass\"".to_string(),
        "    Identifier \"system-keyboard\"".to_string(),
        "    MatchIsKeyboard \"on\"".to_string(),
        format!("    Option \"XkbLayout\" \"{xkb}\""),
    ];
    if xkb.contains(',') {
        out.push("    Option \"XkbOptions\" \"grp:alt_shift_toggle\"".to_string());
    }
    out.push("EndSection".to_string());
    let _ = mc::write_string(&f, &(out.join("\n") + "\n"));
}

fn user_config_dir() -> PathBuf {
    let base = mc::getenv("XDG_CONFIG_HOME", "");
    if !base.is_empty() {
        PathBuf::from(base)
    } else {
        PathBuf::from(mc::getenv("HOME", "")).join(".config")
    }
}

fn set_system(
    root: &str,
    log: &mc::Logger,
    l: &Lang,
    enable_only: bool,
    no_packages: bool,
    original_args: &[String],
) {
    if root.is_empty() && mc::capture("id", &["-u"]).0 != "0" {
        if !mc::have("sudo") {
            log.die("root is required (sudo not found)");
        }
        let me = std::env::current_exe().unwrap_or_else(|_| "mino-lang".into());
        let err = Command::new("sudo").arg(me).args(original_args).exec();
        log.die(&format!("could not run sudo: {err}"));
    }
    enable_locale(root, log, l.locale);
    if enable_only {
        println!("Locale {} generated.", l.locale);
        return;
    }

    set_kv(
        Path::new(&format!("{root}/etc/locale.conf")),
        "LANG",
        l.locale,
    );

    let vc = PathBuf::from(format!("{root}/etc/vconsole.conf"));
    let _ = mc::touch(&vc);
    if !has_prefix_line(&vc, "KEYMAP=") {
        set_kv(&vc, "KEYMAP", "us");
    }
    if !l.font.is_empty() {
        set_kv(&vc, "FONT", l.font);
    } else {
        remove_lines_with_prefix(&vc, "FONT=");
    }
    if root.is_empty() {
        mc::run_quiet("systemctl", &["restart", "systemd-vconsole-setup.service"]);
    }

    write_keyboard(root, log, l.xkb);

    if !no_packages
        && !l.firefox_pack.is_empty()
        && root.is_empty()
        && mc::run_quiet("pacman", &["-Q", "firefox"]).0
    {
        if mc::run_quiet("pacman", &["-Si", l.firefox_pack]).0 {
            if !mc::run("pacman", &["-S", "--needed", "--noconfirm", l.firefox_pack]).0 {
                log.warn(&format!("could not install {}", l.firefox_pack));
            }
        } else {
            log.warn(&format!(
                "package {} not found (run: sudo pacman -Sy), Firefox stays in English",
                l.firefox_pack
            ));
        }
    }
    println!("System language set to {} ({}).", l.name, l.locale);
    println!("Log out and back in (or reboot) to apply it everywhere.");
    if !l.firefox_pack.is_empty() {
        println!("Firefox: choose the language in Settings -> Language after installing the pack.");
    }
}

fn set_user(root: &str, log: &mc::Logger, l: &Lang, code: &str) {
    if root.is_empty() {
        let want = l
            .locale
            .split('.')
            .next()
            .unwrap_or(l.locale)
            .to_lowercase();
        let (out, _) = mc::capture("locale", &["-a"]);
        let found = out.lines().any(|line| {
            let l = line.to_lowercase();
            l == format!("{want}.utf8") || l == format!("{want}.utf-8")
        });
        if !found {
            log.die(&format!(
                "locale {} is not generated yet. Run once: mino-lang --enable {code}",
                l.locale
            ));
        }
    }
    let f = user_config_dir().join("locale.conf");
    set_kv(&f, "LANG", l.locale);
    let (user, _) = mc::capture("id", &["-un"]);
    println!(
        "Language of user {user} set to {} ({}) in {}.",
        l.name,
        l.locale,
        f.display()
    );
    println!("Log out and back in to apply it.");
}

/// Values of every `key=value` line of a file, like `grep '^KEY=' file | cut -d= -f2`.
fn kv_values(file: &Path, key: &str) -> String {
    let Some((lines, _)) = mc::read_lines(file) else {
        return String::new();
    };
    let prefix = format!("{key}=");
    lines
        .into_iter()
        .filter(|l| l.starts_with(&prefix))
        .map(|l| l.split_once('=').map(|x| x.1).unwrap_or("").to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn show(root: &str) {
    fn or_default(v: String, d: &str) -> String {
        if v.is_empty() {
            d.to_string()
        } else {
            v
        }
    }
    let sys = kv_values(Path::new(&format!("{root}/etc/locale.conf")), "LANG");
    let usr = kv_values(&user_config_dir().join("locale.conf"), "LANG");
    let font = kv_values(Path::new(&format!("{root}/etc/vconsole.conf")), "FONT");
    let mut kb = String::new();
    if let Some((lines, _)) = mc::read_lines(format!("{root}/etc/X11/xorg.conf.d/00-keyboard.conf"))
    {
        for line in lines {
            if line.contains("XkbLayout") {
                kb = line
                    .split("\"XkbLayout\" \"")
                    .nth(1)
                    .and_then(|s| s.split('"').next())
                    .map(str::to_string)
                    .unwrap_or(line);
            }
        }
    }
    println!(
        "System language : {}",
        or_default(sys, "not set (en_US.UTF-8 default)")
    );
    println!("User language   : {}", or_default(usr, "not set"));
    println!("Console font    : {}", or_default(font, "default"));
    println!("X keyboard      : {}", or_default(kb, "default (us)"));
}

fn list() {
    println!("{:<6} {:<10} LOCALE", "CODE", "LANGUAGE");
    for l in LANGS {
        println!("{:<6} {:<10} {}", l.code, l.name, l.locale);
    }
}

fn main() {
    let log = mc::logger("mino-lang");
    // Test hook: prefix for all /etc paths; disables locale-gen, pacman, systemctl and sudo.
    let root = mc::getenv("MINO_LANG_ROOT", "");

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut user_mode = false;
    let mut enable_only = false;
    let mut no_packages = false;
    let mut cmd: Option<String> = None;

    for a in &args {
        match a.as_str() {
            "-h" | "--help" | "help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "--user" => user_mode = true,
            "--no-packages" => no_packages = true,
            "--enable" => enable_only = true,
            _ if a.starts_with('-') => {
                log.die(&format!("unknown option: {a} (see: mino-lang --help)"))
            }
            _ if cmd.is_none() => cmd = Some(a.clone()),
            _ => log.die("too many arguments"),
        }
    }

    let Some(cmd) = cmd else {
        print!("{USAGE}");
        std::process::exit(1);
    };

    match cmd.as_str() {
        "list" => list(),
        "show" => show(&root),
        _ => {
            let Some(l) = find_lang(&cmd) else {
                let codes: Vec<&str> = LANGS.iter().map(|l| l.code).collect();
                log.die(&format!(
                    "unsupported language '{cmd}'. Supported: {} ",
                    codes.join(" ")
                ));
            };
            if user_mode {
                set_user(&root, &log, l, &cmd);
            } else {
                set_system(&root, &log, l, enable_only, no_packages, &args);
            }
        }
    }
}
