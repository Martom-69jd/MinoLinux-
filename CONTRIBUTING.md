# Contributing

Thanks for helping. This is a small build kit, so the rules are short.

## Before you open a pull request

```bash
# needs lua 5.4 and luacheck (pacman -S lua luacheck)
luac -p build.lua tools/png2ansi.lua overlay/airootfs/usr/share/mino/lua/mino_util.lua \
        overlay/airootfs/usr/local/bin/{mino-install,mino-lang,mino-session-setup,mino-terminal,mino-files,screenfetch}
luacheck build.lua tools/png2ansi.lua overlay/airootfs/usr/share/mino/lua/mino_util.lua \
         overlay/airootfs/usr/local/bin/{mino-install,mino-lang,mino-session-setup,mino-terminal,mino-files,screenfetch} \
         --config .luacheckrc       # not neofetch: it is a bash script
PREPARE_ONLY=1 lua build.lua         # prepares the profile without building the ISO (needs the archiso package)
MINO_DRY_RUN=1 overlay/airootfs/usr/local/bin/mino-install   # shows what the installer would run
```

If you can, also build the ISO and boot it in QEMU (`run_archiso -i ~/minolinux-out/minolinux-*.iso`), and say what
you tested in the pull request. `mino-install` wipes disks: test it only in a virtual machine.

## Conventions

- Programs are written in **Lua 5.4**, using only the standard library plus `mino_util.lua`; shell is used only where it
  is required (see "Implementation language" in the README).
- Everything the system prints is **English**. Other languages are handled by `mino-lang`, not by translating scripts.
- Keep it small and Arch-like (KISS): the target is x86-64 baseline hardware (Athlon II / Core 2 Duo, 1-4 GB RAM,
  HDD). Anything heavy needs a lightweight fallback (see `mino-terminal`).
- New third-party files need a license entry in `NOTICE.md`.
- Add `# SPDX-License-Identifier: MIT` to new scripts.
- Be honest in the README: say what was tested and what was not.

## Reporting bugs

Open an issue with: your hardware (CPU, RAM, GPU, BIOS/UEFI), the command you ran, and the last 30 lines of the output.
