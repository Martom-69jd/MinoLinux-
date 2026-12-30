// SPDX-License-Identifier: MIT
//! mino-install: install MinoLinux (a minimal Arch-based system for old hardware) onto a WHOLE disk.
//!   BIOS -> MBR + GRUB (i386-pc);  UEFI -> GPT + ESP (/boot) + GRUB (x86_64-efi, --removable)
//!   Root is ext4 (noatime,lazytime,commit=60), swap is zram (lz4), kernel linux-lts, zswap disabled.
//!   The installed system is English; change the language later with: mino-lang
//! This program DESTROYS all data on the selected disk.
//! WARNING: it has not been tested on real hardware. Read it before running.
//! MINO_DRY_RUN=1 prints every command instead of running it (and skips the hardware checks).
//!
//! Every real system tool (`parted`, `pacstrap`, `arch-chroot`, ...) is run with its own argument
//! vector, never through a shell, so a value such as the time zone or the mirror country list can
//! never be misread as shell syntax. Plain file installs (`install -Dm644 ...`) and directory
//! copies (`cp -a ...`) are done directly with Rust's filesystem calls instead of spawning
//! `install`/`cp`, and the root and user passwords are sent to `chpasswd` only through its
//! standard input, never as a command-line argument.

use mino_common as mc;
use std::io::{self, IsTerminal, Write};
use std::path::Path;

struct Ctx {
    dry: bool,
    /// Where the new system is mounted; always "/mnt" in production. Overridable only for testing
    /// (MINO_INSTALL_TARGET), so a test run never has to touch the real /mnt.
    target: String,
}

fn die(msg: impl AsRef<str>) -> ! {
    io::stdout().flush().ok();
    eprintln!("Error: {}", msg.as_ref());
    std::process::exit(1);
}

fn fatal(msg: impl AsRef<str>) -> ! {
    io::stdout().flush().ok();
    eprintln!(
        "Failed: {}\nThe target is left mounted on /mnt for inspection.",
        msg.as_ref()
    );
    std::process::exit(1);
}

/// Format an argv for a human to read in the dry-run transcript. This is display only: real
/// execution always uses the argument vector directly, never a re-parsed string.
fn argv_display(cmd: &str, args: &[&str]) -> String {
    let mut out = cmd.to_string();
    for a in args {
        out.push(' ');
        if a.is_empty()
            || a.chars()
                .any(|c| c.is_whitespace() || c == '\'' || c == '"')
        {
            out.push('\'');
            out.push_str(&a.replace('\'', "'\\''"));
            out.push('\'');
        } else {
            out.push_str(a);
        }
    }
    out
}

impl Ctx {
    /// Run a program that must succeed.
    fn sh(&self, cmd: &str, args: &[&str]) {
        if self.dry {
            println!("+ {}", argv_display(cmd, args));
            return;
        }
        if !mc::run(cmd, args).0 {
            fatal(format!("command failed: {}", argv_display(cmd, args)));
        }
    }

    /// Run a program whose failure is acceptable; returns whether it succeeded.
    fn sh_try(&self, cmd: &str, args: &[&str]) -> bool {
        if self.dry {
            println!("+ {}", argv_display(cmd, args));
            return true;
        }
        mc::run(cmd, args).0
    }

    fn write_target(&self, path: &str, content: &str, mode: Option<u32>) {
        if self.dry {
            match mode {
                Some(m) => println!("+ write {path} (mode {m:o})"),
                None => println!("+ write {path}"),
            }
            return;
        }
        if mc::write_string(path, content).is_err() {
            fatal(format!("cannot write {path}"));
        }
        if let Some(m) = mode {
            if mc::set_mode(path, m).is_err() {
                fatal(format!("cannot chmod {path}"));
            }
        }
    }

    /// Install one file, like `install -D -m MODE src dst`, without spawning `install`.
    fn install(&self, mode: u32, src: &str, dst: &str) {
        if self.dry {
            println!("+ install -Dm{mode:o} {src} {dst}");
            return;
        }
        if mc::install_file(src, dst, mode).is_err() {
            fatal(format!("cannot install {dst}"));
        }
    }

    /// Copy a whole directory tree, like `cp -a src dst`, without spawning `cp`.
    fn copy_tree(&self, src: &str, dst: &str) {
        if self.dry {
            println!("+ cp -a {src} {dst}");
            return;
        }
        if mc::copy_tree(Path::new(src), Path::new(dst)).is_err() {
            fatal(format!("cannot copy {src} to {dst}"));
        }
    }

    fn symlink(&self, target_path: &str, dst: &str) {
        if self.dry {
            println!("+ ln -sf {target_path} {dst}");
            return;
        }
        if mc::symlink_force(target_path, dst).is_err() {
            fatal(format!("cannot symlink {dst}"));
        }
    }

    fn mkdir_p(&self, path: &str) {
        if self.dry {
            println!("+ mkdir -p {path}");
            return;
        }
        if mc::mkdir_p(path).is_err() {
            fatal(format!("cannot create {path}"));
        }
    }

    /// Apply `f` to every line of a target file that must already exist.
    fn edit_target(&self, path: &str, mut f: impl FnMut(&str) -> String) {
        if self.dry {
            println!("+ edit {path}");
            return;
        }
        let Some((mut lines, final_nl)) = mc::read_lines(path) else {
            fatal(format!("cannot read {path}"))
        };
        for line in lines.iter_mut() {
            *line = f(line);
        }
        if mc::write_lines(path, &lines, final_nl).is_err() {
            fatal(format!("cannot write {path}"));
        }
    }

    /// `genfstab -U <target> >> <target>/etc/fstab`, without a shell redirection.
    fn append_fstab(&self) {
        let fstab = format!("{}/etc/fstab", self.target);
        if self.dry {
            println!("+ genfstab -U {} >> {fstab}", self.target);
            return;
        }
        let (bytes, ok) = mc::capture_raw("genfstab", &["-U", &self.target]);
        if !ok {
            fatal("genfstab failed");
        }
        if mc::append_bytes(&fstab, &bytes).is_err() {
            fatal(format!("cannot write {fstab}"));
        }
    }

    fn arch_chroot(&self, args: &[&str]) {
        let mut full = vec![self.target.as_str()];
        full.extend_from_slice(args);
        self.sh("arch-chroot", &full);
    }

    fn arch_chroot_try(&self, args: &[&str]) -> bool {
        let mut full = vec![self.target.as_str()];
        full.extend_from_slice(args);
        self.sh_try("arch-chroot", &full)
    }

    /// Send `user:password` to `chpasswd` inside the target only through its stdin.
    fn set_password(&self, user: &str, password: &str) {
        if self.dry {
            println!("+ echo '{user}:***' | arch-chroot {} chpasswd", self.target);
            return;
        }
        let input = format!("{user}:{password}\n");
        if !mc::run_with_stdin("arch-chroot", &[&self.target, "chpasswd"], &input).0 {
            fatal(format!("chpasswd failed for {user}"));
        }
    }
}

fn flush() {
    io::stdout().flush().ok();
}

/// A line of input, or `None` on end of input. The trailing newline (and a stray `\r`) is removed;
/// nothing else about the line is touched.
fn read_line_raw() -> Option<String> {
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) => None,
        Ok(_) => {
            while line.ends_with('\n') || line.ends_with('\r') {
                line.pop();
            }
            Some(line)
        }
        Err(_) => None,
    }
}

fn ask(prompt: &str, default: &str) -> String {
    print!("{prompt} [{default}]: ");
    flush();
    match read_line_raw() {
        None => die("unexpected end of input"),
        Some(line) if line.is_empty() => default.to_string(),
        Some(line) => line,
    }
}

/// Read one line with terminal echo turned off when stdin is a real terminal (left on, as the
/// shell version did, when stdin is a pipe or file — there is nothing on screen to hide there).
fn read_hidden(prompt: &str) -> String {
    print!("{prompt}: ");
    flush();
    let is_tty = io::stdin().is_terminal();
    let saved = if is_tty {
        termios::Termios::from_fd(0).ok().map(|orig| {
            let mut raw = orig;
            raw.c_lflag &= !termios::ECHO;
            let _ = termios::tcsetattr(0, termios::TCSANOW, &raw);
            orig
        })
    } else {
        None
    };
    let line = read_line_raw();
    if let Some(orig) = saved {
        let _ = termios::tcsetattr(0, termios::TCSANOW, &orig);
    }
    println!();
    line.unwrap_or_else(|| die("unexpected end of input"))
}

fn ask_secret(prompt: &str) -> String {
    loop {
        let p1 = read_hidden(prompt);
        let p2 = read_hidden("Repeat");
        if !p1.is_empty() && p1 == p2 {
            return p1;
        }
        println!("Empty or different, try again.");
    }
}

fn main() {
    let mino_dir = mc::getenv("MINO_DIR", "/usr/share/mino");
    let dry = mc::getenv_flag("MINO_DRY_RUN");
    let target = mc::getenv("MINO_INSTALL_TARGET", "/mnt");
    let ctx = Ctx {
        dry,
        target: target.clone(),
    };

    // ---------- checks ----------
    if !dry {
        if mc::capture("id", &["-u"]).0 != "0" {
            die("run as root");
        }
        for c in [
            "pacstrap",
            "arch-chroot",
            "genfstab",
            "parted",
            "mkfs.ext4",
            "curl",
        ] {
            if !mc::have(c) {
                die(format!("not found: {c}"));
            }
        }
        if !mc::is_dir(&mino_dir) {
            die(format!(
                "{mino_dir} is missing: this is not a MinoLinux image"
            ));
        }
        if !mc::run(
            "curl",
            &[
                "-fsS",
                "-m",
                "10",
                "-o",
                "/dev/null",
                "https://archlinux.org",
            ],
        )
        .0
        {
            die("no network. Connect first: nmtui (or plug in a cable)");
        }
    }

    let uefi = if dry && !mc::getenv("MINO_DRY_UEFI", "").is_empty() {
        mc::getenv("MINO_DRY_UEFI", "") == "1"
    } else {
        mc::is_dir("/sys/firmware/efi/efivars")
    };
    println!("Boot mode: {}", if uefi { "UEFI" } else { "BIOS" });

    // ---------- questions ----------
    println!("\nAvailable disks (ROTA: 1 = HDD, 0 = SSD):");
    let (listing, _) = mc::capture("lsblk", &["-dpno", "NAME,SIZE,ROTA,MODEL,TRAN"]);
    for line in listing.lines() {
        if !line.starts_with("/dev/loop")
            && !line.starts_with("/dev/sr")
            && !line.starts_with("/dev/zram")
            && !line.starts_with("/dev/ram")
        {
            println!("{line}");
        }
    }
    print!("Disk to install to (for example /dev/sda): ");
    flush();
    let disk = match read_line_raw() {
        Some(d) if !d.is_empty() => d,
        _ => die("no disk given"),
    };

    if !dry {
        let is_block = mc::run("test", &["-b", &disk]).0;
        if !is_block || mc::capture("lsblk", &["-dno", "TYPE", &disk]).0 != "disk" {
            die(format!("{disk} is not a disk"));
        }
        let (live_src, _) = mc::capture("findmnt", &["-no", "SOURCE", "/run/archiso/bootmnt"]);
        if !live_src.is_empty() {
            let (pk, _) = mc::capture("lsblk", &["-no", "PKNAME", &live_src]);
            let pk = pk.lines().next().unwrap_or("");
            if !pk.is_empty() && format!("/dev/{pk}") == disk {
                die("this is the disk the live image booted from");
            }
        }
        if let Some((lines, _)) = mc::read_lines("/proc/mounts") {
            if lines.iter().any(|l| l.starts_with(&disk)) {
                die(format!("{disk} has mounted partitions"));
            }
        }
    }

    let host = ask("Host name", "mino");
    let username = ask("User name", "user");
    if !valid_username(&username) {
        die("invalid user name");
    }
    let tz_name = ask("Time zone (Region/City, for example Europe/Berlin)", "UTC");
    if !dry && !mc::exists(format!("/usr/share/zoneinfo/{tz_name}")) {
        die(format!("unknown time zone {tz_name}"));
    }
    println!("Desktop: 1) Openbox   2) Openbox + XFCE (spare)   3) no graphics");
    let desk = ask("Choice", "1");
    if !["1", "2", "3"].contains(&desk.as_str()) {
        die("choose 1, 2 or 3");
    }
    let fallback = ask(
        "Also install the spare kernel 'linux' next to linux-lts? (y/n)",
        "n",
    );
    let rank = ask("Rank the mirrors with reflector? (y/n)", "y");
    let countries = if rank == "y" {
        ask(
            "Mirror countries (English names, comma separated)",
            "Germany,Netherlands",
        )
    } else {
        String::new()
    };
    let root_pw = ask_secret("Root password");
    let user_pw = ask_secret(&format!("Password for {username}"));

    println!();
    println!(
        "EVERYTHING on {disk} will be ERASED. Layout: {}, swap is zram only.",
        if uefi {
            "GPT: 512 MiB ESP + ext4"
        } else {
            "MBR: one ext4 partition"
        }
    );
    print!("To confirm, type the disk path ({disk}): ");
    flush();
    if read_line_raw().as_deref() != Some(disk.as_str()) {
        die("cancelled");
    }

    // ---------- everything below changes the disk ----------
    let part = |n: u32| -> String {
        if disk
            .chars()
            .last()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
        {
            format!("{disk}p{n}")
        } else {
            format!("{disk}{n}")
        }
    };

    ctx.sh("wipefs", &["-af", &disk]);
    let (esp, root): (Option<String>, String) = if uefi {
        ctx.sh(
            "parted",
            &[
                "-s", &disk, "mklabel", "gpt", "mkpart", "ESP", "fat32", "1MiB", "513MiB", "set",
                "1", "esp", "on", "mkpart", "root", "ext4", "513MiB", "100%",
            ],
        );
        (Some(part(1)), part(2))
    } else {
        ctx.sh(
            "parted",
            &[
                "-s", &disk, "mklabel", "msdos", "mkpart", "primary", "ext4", "1MiB", "100%",
                "set", "1", "boot", "on",
            ],
        );
        (None, part(1))
    };
    ctx.sh("partprobe", &[&disk]);
    ctx.sh("udevadm", &["settle"]);
    ctx.sh("sleep", &["1"]);
    if let Some(esp) = &esp {
        ctx.sh("mkfs.fat", &["-F32", esp]);
    }
    ctx.sh("mkfs.ext4", &["-F", "-L", "root", &root]);
    ctx.sh(
        "mount",
        &["-o", "noatime,lazytime,commit=60", &root, &ctx.target],
    );
    if let Some(esp) = &esp {
        let boot = format!("{}/boot", ctx.target);
        ctx.mkdir_p(&boot);
        ctx.sh("mount", &[esp, &boot]);
    }

    // ---------- mirrors and packages ----------
    if rank == "y"
        && !ctx.sh_try(
            "reflector",
            &[
                "--country",
                &countries,
                "--protocol",
                "https",
                "--latest",
                "20",
                "--sort",
                "rate",
                "--save",
                "/etc/pacman.d/mirrorlist",
            ],
        )
    {
        println!("reflector failed, keeping the current mirrorlist");
    }

    let mut pkgs: Vec<String> = [
        "base",
        "linux-lts",
        "linux-firmware",
        "grub",
        "networkmanager",
        "sudo",
        "nano",
        "zram-generator",
        "earlyoom",
        "fastfetch",
        "screenfetch",
        "reflector",
        "smartmontools",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let vendor = mc::read_lines("/proc/cpuinfo")
        .map(|(lines, _)| {
            lines
                .into_iter()
                .find(|l| l.contains("vendor_id"))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    if vendor.contains("GenuineIntel") {
        pkgs.push("intel-ucode".into());
    } else if vendor.contains("AuthenticAMD") {
        pkgs.push("amd-ucode".into());
    }
    if uefi {
        pkgs.push("efibootmgr".into());
    }
    if fallback == "y" {
        pkgs.push("linux".into());
    }
    if desk != "3" {
        pkgs.extend(mc::package_list(format!("{mino_dir}/packages-desktop.txt")));
    }
    if desk == "2" {
        pkgs.extend(mc::package_list(format!("{mino_dir}/packages-xfce.txt")));
    }

    let mut pacstrap_args = vec!["-K".to_string(), ctx.target.clone()];
    pacstrap_args.extend(pkgs);
    let pacstrap_args_ref: Vec<&str> = pacstrap_args.iter().map(String::as_str).collect();
    ctx.sh("pacstrap", &pacstrap_args_ref);
    ctx.append_fstab();

    // ---------- settings from the guide ----------
    ctx.install(
        0o644,
        "/etc/systemd/zram-generator.conf",
        &format!("{}/etc/systemd/zram-generator.conf", ctx.target),
    );
    ctx.install(
        0o644,
        "/etc/sysctl.d/99-mino.conf",
        &format!("{}/etc/sysctl.d/99-mino.conf", ctx.target),
    );
    ctx.install(
        0o644,
        "/etc/udev/rules.d/60-ioschedulers.rules",
        &format!("{}/etc/udev/rules.d/60-ioschedulers.rules", ctx.target),
    );
    ctx.install(
        0o644,
        "/etc/systemd/journald.conf.d/size.conf",
        &format!("{}/etc/systemd/journald.conf.d/size.conf", ctx.target),
    );
    ctx.edit_target(&format!("{}/etc/pacman.conf", ctx.target), |l| {
        if l.starts_with("Color") || l.starts_with("#Color") {
            "Color".to_string()
        } else if l.starts_with("ParallelDownloads") || l.starts_with("#ParallelDownloads") {
            "ParallelDownloads = 5".to_string()
        } else {
            l.to_string()
        }
    });

    // logo, fetch tools, the language command and the Lua helper module removed: the compiled
    // Rust binaries below are self-contained and need nothing extra at runtime.
    let share_mino = format!("{}/usr/share/mino", ctx.target);
    ctx.mkdir_p(&share_mino);
    ctx.install(
        0o644,
        &format!("{mino_dir}/logo.ansi"),
        &format!("{share_mino}/logo.ansi"),
    );
    ctx.install(
        0o644,
        &format!("{mino_dir}/logo.screenfetch"),
        &format!("{share_mino}/logo.screenfetch"),
    );
    ctx.install(
        0o644,
        &format!("{mino_dir}/logo.png"),
        &format!("{share_mino}/logo.png"),
    );
    ctx.install(
        0o644,
        &format!("{mino_dir}/licenses/neofetch-LICENSE.md"),
        &format!("{share_mino}/licenses/neofetch-LICENSE.md"),
    );
    ctx.install(
        0o755,
        "/usr/local/bin/neofetch",
        &format!("{}/usr/local/bin/neofetch", ctx.target),
    );
    ctx.install(
        0o755,
        "/usr/local/bin/screenfetch",
        &format!("{}/usr/local/bin/screenfetch", ctx.target),
    );
    ctx.install(
        0o755,
        "/usr/local/bin/mino-lang",
        &format!("{}/usr/local/bin/mino-lang", ctx.target),
    );
    ctx.install(
        0o644,
        &format!("{mino_dir}/skel/.config/fastfetch/config.jsonc"),
        &format!("{}/etc/skel/.config/fastfetch/config.jsonc", ctx.target),
    );
    ctx.install(
        0o644,
        &format!("{mino_dir}/skel/.config/neofetch/config.conf"),
        &format!("{}/etc/skel/.config/neofetch/config.conf", ctx.target),
    );

    if desk != "3" {
        ctx.install(
            0o755,
            "/usr/local/bin/mino-terminal",
            &format!("{}/usr/local/bin/mino-terminal", ctx.target),
        );
        ctx.install(
            0o755,
            "/usr/local/bin/mino-files",
            &format!("{}/usr/local/bin/mino-files", ctx.target),
        );
        ctx.install(
            0o755,
            "/usr/local/bin/mino-session-setup",
            &format!("{}/usr/local/bin/mino-session-setup", ctx.target),
        );
        // The compiled mino-xinit binary IS the ~/.xinitrc file: xinit execs its client program
        // directly, so a native ELF binary works exactly like a shell script would.
        ctx.install(
            0o755,
            &format!("{mino_dir}/mino-xinit"),
            &format!("{}/etc/skel/.xinitrc", ctx.target),
        );
        ctx.install(
            0o644,
            &format!("{mino_dir}/skel/.bash_profile"),
            &format!("{}/etc/skel/.bash_profile", ctx.target),
        );
        ctx.install(
            0o644,
            &format!("{mino_dir}/skel/.config/mpv/mpv.conf"),
            &format!("{}/etc/skel/.config/mpv/mpv.conf", ctx.target),
        );
        ctx.install(
            0o644,
            &format!("{mino_dir}/firefox-user.js"),
            &format!("{share_mino}/firefox-user.js"),
        );
        ctx.copy_tree(
            &format!("{mino_dir}/templates"),
            &format!("{share_mino}/templates"),
        );
    }

    // ---------- configuration of the new system ----------
    ctx.symlink(
        &format!("/usr/share/zoneinfo/{tz_name}"),
        &format!("{}/etc/localtime", ctx.target),
    );
    ctx.arch_chroot(&["hwclock", "--systohc"]);
    ctx.edit_target(&format!("{}/etc/locale.gen", ctx.target), |l| {
        l.strip_prefix('#')
            .filter(|_| l.starts_with("#en_US.UTF-8 UTF-8"))
            .map(str::to_string)
            .unwrap_or_else(|| l.to_string())
    });
    ctx.arch_chroot(&["locale-gen"]);
    ctx.write_target(
        &format!("{}/etc/locale.conf", ctx.target),
        "LANG=en_US.UTF-8\n",
        None,
    );
    ctx.write_target(
        &format!("{}/etc/vconsole.conf", ctx.target),
        "KEYMAP=us\n",
        None,
    );
    ctx.write_target(
        &format!("{}/etc/hostname", ctx.target),
        &format!("{host}\n"),
        None,
    );
    ctx.arch_chroot(&["useradd", "-m", "-G", "wheel", "-s", "/bin/bash", &username]);
    ctx.write_target(
        &format!("{}/etc/sudoers.d/10-wheel", ctx.target),
        "%wheel ALL=(ALL:ALL) ALL\n",
        Some(0o440),
    );
    ctx.arch_chroot(&[
        "systemctl",
        "enable",
        "NetworkManager.service",
        "earlyoom.service",
    ]);
    ctx.arch_chroot_try(&["systemctl", "disable", "NetworkManager-wait-online.service"]);
    ctx.arch_chroot(&[
        "systemctl",
        "mask",
        "ModemManager.service",
        "avahi-daemon.service",
        "avahi-daemon.socket",
    ]);
    ctx.edit_target(&format!("{}/etc/default/grub", ctx.target), |l| {
        if l.starts_with("GRUB_CMDLINE_LINUX_DEFAULT=") {
            "GRUB_CMDLINE_LINUX_DEFAULT=\"quiet loglevel=3 zswap.enabled=0 nowatchdog\"".to_string()
        } else if l.starts_with("GRUB_DISTRIBUTOR=") {
            "GRUB_DISTRIBUTOR=\"Mino\"".to_string()
        } else {
            l.to_string()
        }
    });
    if uefi {
        ctx.arch_chroot(&[
            "grub-install",
            "--target=x86_64-efi",
            "--efi-directory=/boot",
            "--removable",
        ]);
    } else {
        ctx.arch_chroot(&["grub-install", "--target=i386-pc", &disk]);
    }
    ctx.arch_chroot(&["grub-mkconfig", "-o", "/boot/grub/grub.cfg"]);

    ctx.set_password("root", &root_pw);
    ctx.set_password(&username, &user_pw);

    ctx.sh("sync", &[]);
    ctx.sh("umount", &["-R", &ctx.target]);
    println!();
    println!("Done. Remove the install medium and reboot: reboot");
    println!(
        "The system is in English. To change the language later run: mino-lang list / mino-lang ru"
    );
    if desk != "3" {
        println!("Logging in on tty1 starts Openbox. SESSION=xfce startx starts XFCE. touch ~/.nostartx disables the autostart.");
    }
    if dry {
        println!("(dry run: nothing was changed)");
    }
}

fn valid_username(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_validation() {
        assert!(valid_username("alice"));
        assert!(valid_username("_a-1"));
        assert!(!valid_username("Alice"));
        assert!(!valid_username("1alice"));
        assert!(!valid_username(""));
        assert!(!valid_username("bad user"));
    }

    #[test]
    fn argv_display_quotes_only_when_needed() {
        assert_eq!(argv_display("echo", &["hi"]), "echo hi");
        assert_eq!(argv_display("echo", &["a b"]), "echo 'a b'");
        assert_eq!(argv_display("echo", &["it's"]), "echo 'it'\\''s'");
    }
}
