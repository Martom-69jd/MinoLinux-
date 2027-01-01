# MinoLinux ISO
<div align="center">
  <img src="assets/<img width="600" height="600" alt="40649f70-49f3-464c-82fc-15e87356998a" src="https://github.com/user-attachments/assets/9c4a070b-e932-46fa-8645-e8c1c146c762" />
" alt="MinoLinux Logo" width="140" />
  <h1>MinoLinux</h1>
  <p><strong>Lightweight Arch-based Linux distribution optimized for legacy x86_64 hardware</strong></p>

  <p>
    <a href="https://github.com">Download ISO</a> •
    <a href="#features">Features</a> •
    <a href="#installation">Installation</a>
  </p>
</div>

---

## Screenshots

<p align="center">
  <img src="assets/desktop.png" alt="MinoLinux Openbox Desktop" width="85%" />
</p>

MinoLinux is a lightweight Arch-based distribution for old hardware. The system stays plain Arch: packages come from the
official repositories, and `/etc/os-release` is not replaced (pacman updates would revert it). Branding covers the image
name, the volume label, the boot menu entries and the GRUB entry (GRUB itself appends "Linux" to "Mino").
Output file: `~/minolinux-out/minolinux-<date>-x86_64.iso`.

This is an `archiso` project: a live/install image with the tuning from the guide
(linux-lts, zram + lz4, sysctl, bfq for HDDs, Openbox + tint2, Firefox/mpv, earlyoom, ext4 with noatime).
The image is **x86_64 only** (Athlon II, Core 2 Duo and newer), BIOS and UEFI.

> The ISO is **not built** here: the environment where this project was prepared had no access to Arch mirrors
> and no `pacman`/`mkarchiso`. Only the programs (`cargo build`, `cargo test`, differential comparison with the
> earlier Lua/shell versions on the same inputs, including the full `mino-build` run against a mock releng profile)
> were checked. Everything else needs to be verified on your side: see "Not verified" below.

## Build (not necessary)

On Arch Linux (or in an Arch container), as root:

```bash
sudo pacman -S --needed archiso rust
tar xzf minolinux-iso.tar.gz && cd minolinux-iso
sudo cargo run --release --bin mino-build   # kernel linux-lts; result: ~/minolinux-out/minolinux-*.iso
```

The `rust` package is only needed to *build* the ISO: it compiles its own programs (see "Implementation
language: Rust" below) and installs the compiled binaries into the image, so the finished ISO and any system
installed from it need no Rust toolchain at all.

Without an Arch machine, using Docker:

```bash
docker run --rm -it --privileged -v "$PWD":/work -w /work archlinux:latest \
  bash -c 'pacman -Syu --noconfirm archiso rust && OUT=/work/out cargo run --release --bin mino-build'
```

Everything is stored in your home folder by default (the real user's home, even when run with `sudo`).
In Docker the container's home is not persistent, hence the explicit `OUT=/work/out` above (the ISO appears in `./out`).

Variables: `KERNEL=linux|linux-zen`, `WORK=...` (about 5 GB needed; default `~/minolinux-work`, removed after a successful build), `OUT=...` (default `~/minolinux-out`),
`PREPARE_ONLY=1` (only prepare the profile so you can inspect it), `SKIP_PREFLIGHT=1`.

How it works: `mino-build` (the `mino-build` crate, run via `cargo run --release --bin mino-build`) copies the
**stock releng profile** from your installed `archiso` package (so the boot configs always match your archiso
version), removes what is not needed (ssh, networkd, iwd, zsh), applies `overlay/`, compiles every MinoLinux Rust
program with `cargo build --release` and installs the compiled binaries into the profile (the overlay itself keeps
no binaries: they are a build product, never committed), swaps the kernel, sets squashfs compression to zstd (it
decompresses faster than xz on an old CPU) and runs `mkarchiso`. Before building, it checks that every package
exists in the repositories.

## Build without an Arch machine: GitHub Actions

The project includes `.github/workflows/build-iso.yml`, which builds the ISO inside an Arch container on GitHub's
free runners:

1. Create a new GitHub repository and upload the contents of this project (keep the `.github` folder).
2. Open the **Actions** tab, choose **Build MinoLinux ISO**, click **Run workflow**.
3. When the run finishes, download the `minolinux-iso` artifact from the run page (it contains the `.iso` and `SHA256SUMS`).

This workflow has not been run yet. If it fails, the build log shows the failing step; the most likely causes are
listed in "Not verified" below.

## Test and write to USB

```bash
run_archiso -i ~/minolinux-out/minolinux-*.iso          # QEMU, requires the qemu-desktop package
sudo dd if=~/minolinux-out/minolinux-*.iso of=/dev/sdX bs=4M status=progress oflag=sync   # sdX: YOUR USB stick
```

## Usage

Boot the image; root is logged in automatically on tty1. Then:

- `startx`: live Openbox session, to judge responsiveness on your hardware;
- `nmtui`: network setup;
- `mino-install`: install onto the ENTIRE selected disk (it asks for the disk, host name, user name, time zone,
  desktop, mirrors and passwords; the installed system is English; to confirm you must type the disk path). BIOS: MBR + GRUB, UEFI: GPT + ESP + GRUB.
  It installs over the network (pacstrap); the ISO itself contains only the installer and the settings;
- or `archinstall`, then apply by hand `/etc/sysctl.d/99-mino.conf`,
  `/etc/systemd/zram-generator.conf`, the udev rule and the kernel parameter `zswap.enabled=0`
  (all of them are present in the live system, together with the logo files, the fetch configs and `mino-lang`).

After installation: logging in on tty1 starts Openbox (`touch ~/.nostartx` disables this), and
`SESSION=xfce startx` starts XFCE (if option 2 was chosen). For Firefox, copy `/usr/share/mino/firefox-user.js`
into the profile directory.

In the BIOS, set SATA mode to **AHCI**.

## Logo in fastfetch, neofetch and screenfetch

The logo is the sunset badge with horns, shown as a 40x20-cell truecolor image built from half-block characters
(`/usr/share/mino/logo.ansi`; the transparent PNG is `/usr/share/mino/logo.png`). It works in any terminal with
24-bit color (lxterminal, xterm, ...). On the bare Linux console (tty) colors are only approximated.

- **fastfetch** (installed from the repository): config `~/.config/fastfetch/config.jsonc`, logo type `file-raw`.
- **neofetch**: it no longer appears in the official Arch repositories (the project is archived), so the script
  (MIT, 7.1.0) is bundled as `/usr/local/bin/neofetch`; its license is in `/usr/share/mino/licenses/`.
  Config: `~/.config/neofetch/config.conf`. neofetch measures the logo width by counting characters *including*
  color escape codes, so the config computes that width the same way and compensates with a negative `gap`.
  If you replace the logo, set `_mino_w` in that file to its visible width.
- **screenfetch** (installed from the repository, version 3.9.9 at the time of writing): `/usr/local/bin/screenfetch`
  is a small wrapper that runs the real one with `-a /usr/share/mino/logo.screenfetch` (pass your own `-a` to override).
- Config files come from `/etc/skel` for new users; root in the live session uses symlinks to the same files.
  For an existing user: `mkdir -p ~/.config && cp -r /usr/share/mino/skel/.config/{fastfetch,neofetch} ~/.config/`.
- Other fetch tools (pfetch, hyfetch, macchina, ...) are not configured.
- **Image mode** (terminals with graphics, e.g. kitty/foot): in the fastfetch config use
  `"type": "kitty-direct"` (or `"sixel"`, or `"chafa"` after `pacman -S chafa`) with `"source": "/usr/share/mino/logo.png"`.
  lxterminal cannot display images, so the text logo is the default.
- **Another logo**: `cargo run --release -p png2ansi -- badge.png overlay/airootfs/usr/share/mino/logo.ansi --frame 1 --width 40 --colors 7 --screenfetch overlay/airootfs/usr/share/mino/logo.screenfetch`
  (`--frame` cuts a border, the background is removed automatically, `--colors` limits the palette). The picture is
  decoded directly by the Rust `image` crate (PNG, JPEG, WEBP, GIF, BMP): nothing external like ImageMagick is needed.
  The tool prints the `_mino_w` value for the neofetch config. Rebuild afterwards.

Make sure you have the right to distribute the logo before publishing the ISO.

Checked with a real fastfetch 2.70.0, the bundled neofetch 7.1.0 and screenfetch (GitHub master) in a sandbox, through
a terminal emulator (both locale modes of neofetch included). Not checked in a real lxterminal or on real hardware.

## Disk tuning for HDDs

Set up by the installer for every rotating disk (and kept in the live system):

- root ext4 is mounted with `noatime,lazytime,commit=60`: access times are not written, timestamp updates are
  kept in memory and flushed with the journal, and the journal commits once a minute instead of every 5 seconds;
- I/O scheduler `bfq` (udev rule in `/etc/udev/rules.d/60-ioschedulers.rules`), so a large copy does not freeze the desktop;
- read-ahead raised to 1 MiB on rotating disks (`queue/read_ahead_kb`), so sequential reads need fewer seeks;
- `vm.dirty_*` thresholds and `vm.swappiness=100` (the swap is in zram, so it is cheap) keep writeback in small steps;
- SSD/NVMe devices are not touched by these rules.

Trade-off: `commit=60` can lose up to a minute of recent writes after a power cut. Not changed: `data=writeback`
(it can expose stale file contents after a crash).

Not verified on real hardware: the effect of each setting. Measure before and after with `iostat -x 1` (package `sysstat`)
and a copy of a large file while you browse.

## Implementation language: Rust

Everything that is a program in this project is written in **Rust**, as a Cargo workspace rooted at the repository's
own `Cargo.toml`: `mino-build` (replaces the old `build.lua`), `png2ansi`, and the programs in `/usr/local/bin`
(`mino-install`, `mino-lang`, `mino-session-setup`, `mino-terminal`, `mino-files`, `screenfetch`), plus `mino-xinit`,
which is installed as `~/.xinitrc` itself: `xinit` runs its client program by calling `execvp()` on it directly, so a
compiled ELF binary works exactly like a shell script would. They share one library crate, `mino-common`
(`crates/mino-common`). None of them build a shell command line: every real external tool (`parted`, `pacstrap`,
`arch-chroot`, `mkarchiso`, ...) is run with its own argument vector (`std::process::Command`), so a value with
spaces, quotes or `$` in it cannot be misread as shell syntax, which the old shq-escaped shell strings could not fully
rule out. `mino-common` also checks whether a program exists by searching `$PATH` directly, and copies and installs
files with Rust's own filesystem calls, rather than spawning `command -v`, `cp` or `install` just to do it.

These programs are compiled once, at ISO build time: `mino-build` runs `cargo build --release --workspace --exclude
png2ansi` and copies the resulting binaries into the profile's `airootfs`, replacing whatever the overlay carried at
those paths (the overlay itself keeps no compiled binaries: they are a build product, never committed to the
repository). This also means neither the live image nor an installed system needs a Lua or Rust toolchain at
runtime: only a C library (glibc, already part of `base`). A Rust toolchain (`pacman -S rust`) is needed only on the
machine that builds the ISO.

What is deliberately **not** Rust:

- `overlay/airootfs/usr/local/bin/neofetch`: a third-party bash script (MIT); it also sources its config
  `~/.config/neofetch/config.conf`, which therefore has to stay bash.
- `~/.bash_profile` (read by bash).
- Data files: kitty/Openbox/fastfetch configs, the GitHub workflow, package lists. `profiledef.sh` is bash because
  `mkarchiso` sources it; `mino-build` only edits it.

`mino-install` understands `MINO_DRY_RUN=1` (and `MINO_DRY_UEFI=0|1`, `MINO_INSTALL_TARGET=...`): it asks its
questions and prints every command instead of running it, so you can review exactly what it would do.

## Terminal and file manager in the startx session

`startx` starts Openbox with **kitty** as the terminal and **Nautilus** as the file manager.

| Keys | Action |
|---|---|
| Ctrl+Alt+T or Super+Enter | terminal (`mino-terminal`) |
| Super+E | file manager (`mino-files`) |
| Super+B | Firefox |
| right click on the desktop | menu: terminal, files, web browser, text editor, settings, exit |

On the first login `mino-session-setup` (called from `~/.xinitrc`) creates `~/.config/openbox/menu.xml`,
`~/.config/openbox/rc.xml` (the system default plus these keys; the default Super+E, which starts Konqueror, is
replaced), `~/.config/kitty/kitty.conf`, and makes Nautilus the default handler for folders. Each step runs only if
its file does not exist yet, so your own changes are never overwritten; delete a file to get it back.
`TERMINAL=mino-terminal` is exported for programs that open a terminal.

Two things to know on old hardware (neither is verified on real machines):

- **kitty needs OpenGL 3.3.** Many Core 2 era boards have Intel GMA 3100/X4500 graphics, which only do OpenGL 2.1
  as far as I know, so kitty would not start there. `mino-terminal` therefore falls back to **lxterminal** when kitty
  exits with an error within 3 seconds (`MINO_TERMINAL_GRACE` changes that). Radeon HD 4000/5000 cards should be fine.
- **Nautilus is a GNOME application** and much heavier than PCManFM: it pulls GTK4, libadwaita and many GNOME
  libraries, so the ISO and the installed system get noticeably bigger and it uses more RAM when open (measure with
  `free -m`). `~/.xinitrc` exports `GSK_RENDERER=cairo` so GTK4 draws in software instead of using OpenGL. PCManFM
  stays installed and `mino-files` uses it if Nautilus is missing. To go back to the light setup, remove `kitty` and
  `nautilus` from `overlay/airootfs/usr/share/mino/packages-desktop.txt`.

Tested: the fallbacks of `mino-terminal` and `mino-files` with stub programs, and `mino-session-setup` plus the keys
and the menu with a real Openbox 3.6.1 in a virtual X server (the default `rc.xml` of Ubuntu's package was used as
the source). kitty and Nautilus themselves were not run.

## Language

The whole system is English: the live image, the installer and the installed system. The language changes only by
command, with `mino-lang`:

```bash
mino-lang list              # supported languages: en ru de fr es it
mino-lang show              # current settings
mino-lang ru                # system-wide (asks for sudo); log out and in, or reboot, afterwards
mino-lang --user de         # only for the current user (the locale must exist: sudo mino-lang --enable de)
mino-lang en                # back to English
```

A system-wide change enables the locale in `/etc/locale.gen` and runs `locale-gen`, writes `LANG` to
`/etc/locale.conf`, sets a console font where one is needed (Cyrillic: `cyr-sun16`), writes the X keyboard layouts to
`/etc/X11/xorg.conf.d/00-keyboard.conf` (second layout switched with Alt+Shift) and installs the Firefox language pack
(`firefox-i18n-<lang>`) if Firefox is present (`--no-packages` skips this). A keyboard file that was not created by
`mino-lang` is never overwritten. Tested against a fake root directory (locale.gen, locale.conf, vconsole.conf and
the keyboard file); `locale-gen`, `pacman`, `sudo` and the per-user locale (`~/.config/locale.conf`, read by Arch's
`/etc/profile.d/locale.sh`) were not exercised on a real system.

## License and publishing the source

The project is open source under the **MIT license** (`LICENSE`). Parts that are *not* MIT (the logo, the bundled
neofetch, trademarks, and what to do when you distribute a built ISO) are listed in `NOTICE.md`; please read it
before publishing: in particular the logo needs a license decided by its owner. How to contribute: `CONTRIBUTING.md`.

Publishing the source on GitHub:

```bash
tar xzf minolinux-iso.tar.gz && cd minolinux-iso
git init -b main && git add . && git commit -m "Initial commit"
gh repo create minolinux --public --source=. --push        # GitHub CLI; or create an empty repo on github.com and:
# git remote add origin git@github.com:<you>/minolinux.git && git push -u origin main
```

After the push, the **Actions** tab can build the ISO (see "Build without an Arch machine" above).

## Customization

- Live image packages: `packages.x86_64`; desktop: `overlay/airootfs/usr/share/mino/packages-desktop.txt`
  (the installer uses the same list).
- zram/sysctl settings: `overlay/airootfs/etc/...`; the installer copies them into the installed system.
- The installer installs `linux-firmware` in full (hundreds of MB): on a slow network, replace it
  in the `PKGS` array with just the vendor packages you need.

## Not verified (check before using on a real disk)

1. The `mkarchiso` build itself has never been run. If `mino-build` stops with a message about the releng format,
   check `/usr/share/archiso/configs/releng`: its structure may have changed.
2. Package names (`pcmanfm-gtk3`, `firefox-ublock-origin`, `obconf`, etc.): the preflight check lists any that do not exist.
3. `mino-install` has never been run on a real disk: try it first in a virtual machine
   (QEMU/VirtualBox with an empty disk), and only then on real hardware. It wipes the whole disk.
4. Everything the system prints is English. `mino-lang ru` sets the console font `cyr-sun16` (from the `kbd` package);
   this was not checked on a real console. If Cyrillic shows as garbage there, run `setfont cyr-sun16`.
5. The Rust rewrite was checked against the earlier Lua/shell versions in a sandbox (`cargo test`, identical output
   on a mock releng profile including the full `mino-build` run, fake roots, stub programs, a real Openbox in a
   virtual X server) and `mino-install` was checked only in dry-run mode; see the sections above. None of it
   replaces a test on real hardware.
6. The live session runs as root (like the standard Arch image).
