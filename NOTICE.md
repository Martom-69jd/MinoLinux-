# Licenses and third-party material

## What the MIT license in `LICENSE` covers

The scripts, configuration files and documentation written for this project: everything under `crates/`
(the Rust workspace: `mino-common`, `mino-build`, `png2ansi`, and the programs in `/usr/local/bin`),
`.github/`, everything under `overlay/` except the items listed below, and the README.

## What it does NOT cover

1. **The logo** (`overlay/airootfs/usr/share/mino/logo.png`, `logo.ansi`, `logo.screenfetch`).
   It is artwork supplied by the project owner. Its license is not stated here and is **not** MIT.
   Before publishing, the owner must either state a license for it (for example CC BY-SA 4.0) or replace it
   with their own artwork (see `crates/png2ansi` in the README).
2. **neofetch** (`overlay/airootfs/usr/local/bin/neofetch`): copyright (c) 2015-2021 Dylan Araps, MIT license.
   The license text is in `overlay/airootfs/usr/share/mino/licenses/neofetch-LICENSE.md` and must stay with it.
3. **Names and trademarks.** "Arch Linux" and its logo belong to the Arch Linux project; MinoLinux is an
   independent, unofficial, Arch-based project and is not affiliated with or endorsed by Arch Linux.
   "Linux" is a trademark of Linus Torvalds.

## The built ISO

This repository is only a build kit: it contains no Arch packages. The ISO that `mino-build` produces does:
the Linux kernel, GNU tools, Firefox, Nautilus, kitty and many other packages under their own licenses
(many are GPL). If you distribute an ISO, you are responsible for complying with those licenses, including
making the corresponding source available. Arch Linux publishes package sources and build files
(https://gitlab.archlinux.org/archlinux/packaging/packages), and a link to the exact package versions used,
together with the output of `pacman -Q` from the live image, is the usual way to meet that obligation.
Check the requirements yourself or ask a lawyer: this file is not legal advice.

## Third-party Rust crates

`mino-install` (shipped in the ISO) depends on two crates beyond `mino-common`: `termios` (MIT) and
`libc` (MIT OR Apache-2.0), both used only to turn off terminal echo while reading a password. Every
other shipped binary (`mino-lang`, `mino-session-setup`, `mino-terminal`, `mino-files`, `screenfetch`,
`mino-xinit`) depends on nothing beyond the Rust standard library and `mino-common`.

Two crates are used only by host-side tools that never ship in the ISO: `mino-build` (the ISO
assembler) depends on `sha2` (MIT OR Apache-2.0) to compute the checksum file, and `png2ansi` (for
regenerating the logo) depends on `image` (MIT OR Apache-2.0) and its own decoder dependencies. Run
`cargo metadata` or `cargo tree` in the repository for the exact dependency list and versions in use.
