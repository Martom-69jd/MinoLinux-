// SPDX-License-Identifier: MIT
//! Build the MinoLinux (Arch-based) live/install ISO on top of the stock releng profile from the
//! archiso package.
//!
//! Run from the repository root, as root, on Arch Linux (or in an Arch container):
//!   sudo ./target/release/mino-build        (after `cargo build --release`)
//!   sudo cargo run --release --bin mino-build
//!
//! Variables: KERNEL=linux-lts|linux|linux-zen   WORK=~/minolinux-work   OUT=~/minolinux-out
//!            RELENG=/usr/share/archiso/configs/releng   PREPARE_ONLY=1   SKIP_PREFLIGHT=1
//!
//! Unlike the old build.lua, nothing here is built as a shell command line: every real external
//! tool (`mkarchiso`, `pacman`, `bash -n`) is run with its own argument vector, and everything
//! that copying, deleting or editing files used to do through `cp`, `rm` and `sed` is now done
//! directly with Rust's own filesystem calls (see `mino_common::copy_tree`), with no subprocess
//! spawned at all for those steps.

use mino_common as mc;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

fn msg(text: &str) {
    println!("\n==> {text}");
}

/// Compile the Rust programs that ship inside the ISO and copy them into the profile's airootfs,
/// replacing whatever the overlay carried at those paths (the overlay keeps no compiled binaries
/// of its own: they are a build product, not something to commit to the repository).
///
/// `png2ansi` is excluded: it is a host-side tool for regenerating the logo, not something the
/// live system or an installed system ever runs, and it pulls in the `image` crate, which the
/// shipped binaries otherwise have no reason to depend on.
fn inject_rust_binaries(here: &Path, airootfs: &Path) {
    msg("Compiling the MinoLinux Rust programs (cargo build --release)");
    let (ok, _) = mc::run(
        "cargo",
        &[
            "build",
            "--release",
            "--manifest-path",
            here.join("Cargo.toml").to_str().unwrap_or(""),
            "--workspace",
            "--exclude",
            "png2ansi",
        ],
    );
    if !ok {
        mc::die("cargo build failed; fix the compiler errors above and try again");
    }

    let release = here.join("target/release");
    let bin = |name: &str| release.join(name);

    msg("Installing the compiled binaries into the image (replacing the overlay's placeholders)");
    // (compiled binary name, destination relative to airootfs)
    let placements: &[(&str, &str)] = &[
        ("mino-install", "usr/local/bin/mino-install"),
        ("mino-lang", "usr/local/bin/mino-lang"),
        ("mino-session-setup", "usr/local/bin/mino-session-setup"),
        ("mino-terminal", "usr/local/bin/mino-terminal"),
        ("mino-files", "usr/local/bin/mino-files"),
        ("screenfetch", "usr/local/bin/screenfetch"),
        ("mino-xinit", "usr/share/mino/mino-xinit"),
    ];
    for (name, dest) in placements {
        let src = bin(name);
        if !mc::is_file(&src) {
            mc::die(format!("cargo build did not produce {}", src.display()));
        }
        mc::install_file(&src, airootfs.join(dest), 0o755)
            .unwrap_or_else(|e| mc::die(format!("cannot install {dest}: {e}")));
    }

    // ~/.xinitrc (shipped via /etc/skel, and the live image's own ~/.xinitrc) is this compiled
    // binary itself: xinit execs its client program directly, so a native ELF binary works exactly
    // like a shell script would. A symlink keeps one compiled copy on disk instead of two.
    let xinitrc = airootfs.join("usr/share/mino/skel/.xinitrc");
    let _ = fs::remove_file(&xinitrc);
    std::os::unix::fs::symlink("/usr/share/mino/mino-xinit", &xinitrc)
        .unwrap_or_else(|e| mc::die(format!("cannot symlink {}: {e}", xinitrc.display())));
}

fn main() {
    let here = std::env::current_dir()
        .unwrap_or_else(|e| mc::die(format!("cannot read the current directory: {e}")));
    if !mc::is_file(here.join("packages.x86_64")) || !mc::is_dir(here.join("overlay/airootfs")) {
        mc::die(format!(
            "{} does not look like the MinoLinux repository root (no packages.x86_64 / overlay/airootfs here). \
             Run this from the repository root.",
            here.display()
        ));
    }

    let kernel = mc::getenv("KERNEL", "linux-lts");
    let releng = PathBuf::from(mc::getenv("RELENG", "/usr/share/archiso/configs/releng"));
    let prepare_only = mc::getenv_flag("PREPARE_ONLY");
    let skip_preflight = mc::getenv_flag("SKIP_PREFLIGHT");
    let sudo_user = mc::getenv("SUDO_USER", "");

    // Everything lives in the home folder of the real user by default (also when started with sudo).
    let build_user = {
        let v = mc::getenv("SUDO_USER", "");
        if !v.is_empty() {
            v
        } else {
            mc::getenv("USER", "root")
        }
    };
    let user_home = {
        let h = mc::home_of(&build_user);
        if h.is_empty() {
            mc::getenv("HOME", "")
        } else {
            h
        }
    };
    let work = PathBuf::from(mc::getenv("WORK", &format!("{user_home}/minolinux-work")));
    let out = PathBuf::from(mc::getenv("OUT", &format!("{user_home}/minolinux-out")));
    let profile = work.join("profile");
    let airootfs = profile.join("airootfs");

    if !["linux", "linux-lts", "linux-zen"].contains(&kernel.as_str()) {
        mc::die("KERNEL must be linux, linux-lts or linux-zen");
    }
    if work.as_os_str().is_empty() || work == Path::new("/") {
        mc::die("invalid WORK");
    }
    if !prepare_only {
        if mc::capture("id", &["-u"]).0 != "0" {
            mc::die("run as root: sudo ./target/release/mino-build");
        }
        if !mc::have("mkarchiso") {
            mc::die("mkarchiso not found (pacman -S archiso)");
        }
    }
    if !mc::is_dir(&releng) {
        mc::die(format!(
            "releng profile not found: {} (install the archiso package)",
            releng.display()
        ));
    }

    msg(&format!(
        "Copying the releng profile -> {}",
        profile.display()
    ));
    mc::mkdir_p(&work)
        .unwrap_or_else(|e| mc::die(format!("cannot create {}: {e}", work.display())));
    let _ = fs::remove_dir_all(&profile);
    mc::copy_tree(&releng, &profile)
        .unwrap_or_else(|e| mc::die(format!("cannot copy the releng profile: {e}")));

    msg("Removing what is not needed from releng (ssh, systemd-networkd/resolved, iwd, zsh, speech, guest agents)");
    delete_matching_files(
        &airootfs.join("etc"),
        &[
            "iwd.service",
            "sshd.service",
            "systemd-network*",
            "systemd-resolved.service",
            "livecd-*",
            "qemu-guest-agent.service",
            "vboxservice.service",
            "vmtoolsd.service",
            "vmware-vmblock-fuse.service",
            "hv_*.service",
        ],
    );
    for p in [
        airootfs.join("etc/systemd/network"),
        airootfs.join("etc/ssh"),
        airootfs.join("etc/zsh"),
    ] {
        let _ = fs::remove_dir_all(p);
    }
    for p in [
        airootfs.join("etc/resolv.conf"),
        airootfs.join("root/.zlogin"),
        airootfs.join("root/.zshrc"),
    ] {
        let _ = fs::remove_file(p);
    }
    let _ = mc::edit_lines(airootfs.join("etc/passwd"), |l| {
        l.replacen("/usr/bin/zsh", "/usr/bin/bash", 1)
    });

    msg("Applying the overlay");
    mc::copy_tree(&here.join("overlay/airootfs"), &airootfs)
        .unwrap_or_else(|e| mc::die(format!("cannot apply the overlay: {e}")));

    inject_rust_binaries(&here, &airootfs);

    msg(&format!("Package list (kernel: {kernel})"));
    {
        let base = mc::read_to_string(here.join("packages.x86_64"))
            .unwrap_or_else(|| mc::die("packages.x86_64 not found"));
        let desktop =
            mc::read_to_string(here.join("overlay/airootfs/usr/share/mino/packages-desktop.txt"))
                .unwrap_or_default();
        let base = base.replace("@KERNEL@", &kernel);
        let content = format!("{base}# --- desktop (packages-desktop.txt) ---\n{desktop}");
        mc::write_string(profile.join("packages.x86_64"), &content)
            .unwrap_or_else(|e| mc::die(format!("cannot write packages.x86_64: {e}")));
    }

    let boot_dirs = [
        profile.join("syslinux"),
        profile.join("efiboot"),
        profile.join("grub"),
    ];
    let boot_dir_refs: Vec<&Path> = boot_dirs.iter().map(PathBuf::as_path).collect();

    if kernel != "linux" {
        msg(&format!(
            "Switching boot loaders and the initramfs preset to {kernel}"
        ));
        let preset_path = airootfs.join("etc/mkinitcpio.d/linux.preset");
        let preset = mc::read_to_string(&preset_path).unwrap_or_else(|| {
            mc::die("releng has no airootfs/etc/mkinitcpio.d/linux.preset: the profile format changed, see the README")
        });
        let preset = preset
            .replace("vmlinuz-linux", &format!("vmlinuz-{kernel}"))
            .replace("initramfs-linux", &format!("initramfs-{kernel}"));
        mc::write_string(
            airootfs.join(format!("etc/mkinitcpio.d/{kernel}.preset")),
            &preset,
        )
        .unwrap_or_else(|e| mc::die(format!("cannot write the {kernel} preset: {e}")));
        let _ = fs::remove_file(&preset_path);

        let old_img = "initramfs-linux.img";
        let new_img = format!("initramfs-{kernel}.img");
        for f in mc::find_files(&boot_dir_refs) {
            let _ = mc::edit_lines(&f, |l| swap_vmlinuz(l, &kernel).replace(old_img, &new_img));
        }
        println!("Remaining mentions of the old kernel name (should be empty):");
        for f in mc::find_files(&boot_dir_refs) {
            if let Some((lines, _)) = mc::read_lines(&f) {
                for (n, l) in lines.iter().enumerate() {
                    if swap_vmlinuz(l, &kernel) != *l || l.contains(old_img) {
                        println!("{}:{}:{}", f.display(), n + 1, l);
                    }
                }
            }
        }
    }

    msg("Branding: MinoLinux in the boot menus (syslinux / systemd-boot / grub)");
    for f in mc::find_files(&boot_dir_refs) {
        let _ = mc::edit_lines(&f, |l| l.replace("Arch Linux", "MinoLinux"));
    }

    msg("initramfs: removing the PXE hooks (network/NFS/NBD boot is not needed)");
    {
        let f = airootfs.join("etc/mkinitcpio.conf.d/archiso.conf");
        if mc::is_file(&f) {
            let _ = mc::edit_lines(&f, remove_pxe_hooks);
            if let Some((lines, _)) = mc::read_lines(&f) {
                for (n, l) in lines.iter().enumerate() {
                    if l.starts_with("HOOKS") {
                        println!("{}:{}", n + 1, l);
                    }
                }
            }
        }
    }

    msg("profiledef.sh: image name, zstd squashfs compression (decompresses faster than xz on an old CPU)");
    {
        let f = profile.join("profiledef.sh");
        let _ = mc::edit_lines(&f, |l| {
            if l.starts_with("iso_name=") {
                "iso_name=\"minolinux\"".to_string()
            } else if let Some(rest) = l.strip_prefix("iso_label=\"ARCH_") {
                format!("iso_label=\"MINO_{rest}")
            } else if l.starts_with("iso_application=") {
                "iso_application=\"MinoLinux live/install ISO\"".to_string()
            } else if l.starts_with("iso_publisher=") {
                "iso_publisher=\"local build\"".to_string()
            } else if l.starts_with("airootfs_image_tool_options=") {
                "airootfs_image_tool_options=('-comp' 'zstd' '-Xcompression-level' '15' '-b' '1M')"
                    .to_string()
            } else {
                l.to_string()
            }
        });
        let _ = mc::append_string(
            &f,
            "\nfile_permissions+=(\n  \
             [\"/usr/local/bin/mino-install\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/mino-lang\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/neofetch\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/screenfetch\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/mino-terminal\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/mino-files\"]=\"0:0:755\"\n  \
             [\"/usr/local/bin/mino-session-setup\"]=\"0:0:755\"\n  \
             [\"/usr/share/mino/mino-xinit\"]=\"0:0:755\"\n)\n",
        );
        if !mc::run_quiet("bash", &["-n", f.to_str().unwrap_or("")]).0 {
            mc::die(
                "profiledef.sh does not pass bash -n after the edit (the releng format changed)",
            );
        }
    }

    if prepare_only {
        msg(&format!(
            "Profile prepared: {} (PREPARE_ONLY)",
            profile.display()
        ));
        return;
    }

    if !skip_preflight {
        msg("Checking that every package exists in the repositories (pacman -Si, uses your system pacman.conf)");
        let mut missing = Vec::new();
        for pkg in mc::package_list(profile.join("packages.x86_64")) {
            if !mc::run_quiet("pacman", &["-Si", &pkg]).0 {
                missing.push(pkg);
            }
        }
        if !missing.is_empty() {
            eprintln!("Not found: {}", missing.join(" "));
            eprintln!("Run pacman -Syu (stale databases?) or fix the package lists. Bypass: SKIP_PREFLIGHT=1");
            std::process::exit(1);
        }
    }

    msg("Building the ISO (mkarchiso)");
    let work_w = work.join("w");
    let _ = fs::remove_dir_all(&work_w);
    mc::mkdir_p(&out).unwrap_or_else(|e| mc::die(format!("cannot create {}: {e}", out.display())));
    let (ok, _) = mc::run(
        "mkarchiso",
        &[
            "-v",
            "-w",
            work_w.to_str().unwrap_or(""),
            "-o",
            out.to_str().unwrap_or(""),
            profile.to_str().unwrap_or(""),
        ],
    );
    if !ok {
        mc::die("mkarchiso failed");
    }

    msg("Done");
    let isos = list_isos(&out);
    for iso in &isos {
        let len = fs::metadata(iso).map(|m| m.len()).unwrap_or(0);
        println!(
            "{}  {}",
            human_size(len),
            iso.file_name().unwrap().to_string_lossy()
        );
    }
    if let Err(e) = write_checksums(&out, &isos) {
        eprintln!("mino-build: could not write SHA256SUMS: {e}");
    } else if let Some(sums) = mc::read_to_string(out.join("SHA256SUMS")) {
        print!("{sums}");
    }
    let _ = fs::remove_dir_all(&work_w); // frees several GB in the home folder
    if !sudo_user.is_empty() {
        mc::run_quiet(
            "chown",
            &[
                "-R",
                &format!("{sudo_user}:"),
                out.to_str().unwrap_or(""),
                work.to_str().unwrap_or(""),
            ],
        );
    }
    println!("ISO saved in: {}", out.display());
}

/// Replace "vmlinuz-linux" with "vmlinuz-<kernel>", but only when it is a whole word (followed by
/// whitespace or the end of the line), so "vmlinuz-linux.efi" and "vmlinuz-linux-hardened" are left
/// alone.
fn swap_vmlinuz(line: &str, kernel: &str) -> String {
    const NEEDLE: &str = "vmlinuz-linux";
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(NEEDLE) {
        out.push_str(&rest[..i]);
        let after = &rest[i + NEEDLE.len()..];
        let next_char = after.chars().next();
        if next_char.is_none() || next_char.unwrap().is_whitespace() {
            out.push_str("vmlinuz-");
            out.push_str(kernel);
        } else {
            out.push_str(NEEDLE);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Remove every ` archiso_pxe_<word>` token (the hook names used for network/NFS/NBD boot),
/// each with the single space before it, like the shell's `sed -E 's/ archiso_pxe_[a-z_]+//g'`.
fn remove_pxe_hooks(line: &str) -> String {
    const MARK: &str = " archiso_pxe_";
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if line[i..].starts_with(MARK) {
            let mut j = i + MARK.len();
            while j < bytes.len() && (bytes[j].is_ascii_lowercase() || bytes[j] == b'_') {
                j += 1;
            }
            if j > i + MARK.len() {
                i = j;
                continue;
            }
        }
        let ch_len = line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&line[i..i + ch_len]);
        i += ch_len;
    }
    out
}

fn glob_match(name: &str, pattern: &str) -> bool {
    match pattern.split_once('*') {
        None => name == pattern,
        Some((prefix, suffix)) => {
            name.len() >= prefix.len() + suffix.len()
                && name.starts_with(prefix)
                && name.ends_with(suffix)
        }
    }
}

/// Recursively delete non-directory entries (plain files and symlinks) under `dir` whose file
/// name matches one of `patterns` (each `*` is a single wildcard run of `[a-z_]` or more).
fn delete_matching_files(dir: &Path, patterns: &[&str]) {
    fn walk(dir: &Path, patterns: &[&str]) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                walk(&path, patterns);
            } else {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if patterns.iter().any(|p| glob_match(&name, p)) {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    }
    walk(dir, patterns);
}

fn list_isos(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "iso").unwrap_or(false))
        .collect();
    v.sort();
    v
}

fn write_checksums(dir: &Path, isos: &[PathBuf]) -> std::io::Result<()> {
    let mut out = String::new();
    for iso in isos {
        let bytes = fs::read(iso)?;
        let hash = Sha256::digest(&bytes);
        let name = iso.file_name().unwrap().to_string_lossy();
        out.push_str(&format!("{:x}  ./{name}\n", hash));
    }
    fs::write(dir.join("SHA256SUMS"), out)
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes}{}", UNITS[0])
    } else {
        format!("{size:.1}{}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_vmlinuz_is_a_whole_word_match() {
        assert_eq!(
            swap_vmlinuz("LINUX /x/vmlinuz-linux", "linux-lts"),
            "LINUX /x/vmlinuz-linux-lts"
        );
        assert_eq!(
            swap_vmlinuz("vmlinuz-linux.efi", "linux-lts"),
            "vmlinuz-linux.efi"
        );
        assert_eq!(
            swap_vmlinuz("vmlinuz-linux-hardened", "linux-lts"),
            "vmlinuz-linux-hardened"
        );
        assert_eq!(
            swap_vmlinuz("a vmlinuz-linux\tb", "linux-zen"),
            "a vmlinuz-linux-zen\tb"
        );
    }

    #[test]
    fn pxe_hooks_are_stripped() {
        let line = "HOOKS=(base udev archiso archiso_pxe_common archiso_pxe_nbd block)";
        assert_eq!(remove_pxe_hooks(line), "HOOKS=(base udev archiso block)");
    }

    #[test]
    fn glob_matches_patterns_used_here() {
        assert!(glob_match("systemd-networkd.service", "systemd-network*"));
        assert!(glob_match("hv_fcopy_daemon.service", "hv_*.service"));
        assert!(!glob_match("hv_fcopy_daemon.socket", "hv_*.service"));
        assert!(glob_match("sshd.service", "sshd.service"));
        assert!(!glob_match("sshd.socket", "sshd.service"));
    }
}
