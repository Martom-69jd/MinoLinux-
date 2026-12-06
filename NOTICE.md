# Licenses and third-party material

## What the MIT license in `LICENSE` covers

The scripts, configuration files and documentation written for this project: `build.lua`, `tools/`,
`.github/`, everything under `overlay/` except the items listed below, and the README.

## What it does NOT cover

1. **The logo** (`overlay/airootfs/usr/share/mino/logo.png`, `logo.ansi`, `logo.screenfetch`).
   It is artwork supplied by the project owner. Its license is not stated here and is **not** MIT.
   Before publishing, the owner must either state a license for it (for example CC BY-SA 4.0) or replace it
   with their own artwork (see `tools/png2ansi.lua` in the README).
2. **neofetch** (`overlay/airootfs/usr/local/bin/neofetch`): copyright (c) 2015-2021 Dylan Araps, MIT license.
   The license text is in `overlay/airootfs/usr/share/mino/licenses/neofetch-LICENSE.md` and must stay with it.
3. **Names and trademarks.** "Arch Linux" and its logo belong to the Arch Linux project; MinoLinux is an
   independent, unofficial, Arch-based project and is not affiliated with or endorsed by Arch Linux.
   "Linux" is a trademark of Linus Torvalds.

## The built ISO

This repository is only a build kit: it contains no Arch packages. The ISO that `build.lua` produces does:
the Linux kernel, GNU tools, Firefox, Nautilus, kitty and many other packages under their own licenses
(many are GPL). If you distribute an ISO, you are responsible for complying with those licenses, including
making the corresponding source available. Arch Linux publishes package sources and build files
(https://gitlab.archlinux.org/archlinux/packaging/packages), and a link to the exact package versions used,
together with the output of `pacman -Q` from the live image, is the usual way to meet that obligation.
Check the requirements yourself or ask a lawyer: this file is not legal advice.
