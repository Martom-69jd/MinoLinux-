# Contributing

Thanks for helping. This is a small build kit, so the rules are short.

## Before you open a pull request

```bash
# needs a Rust toolchain (pacman -S rust)
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
PREPARE_ONLY=1 cargo run --release --bin mino-build   # prepares the profile without building the ISO
                                                        # (needs the archiso package)
MINO_DRY_RUN=1 cargo run --release --bin mino-install  # shows what the installer would run
```

If you can, also build the ISO and boot it in QEMU (`run_archiso -i ~/minolinux-out/minolinux-*.iso`), and say what
you tested in the pull request. `mino-install` wipes disks: test it only in a virtual machine.

## Conventions

- Programs are written in **Rust**, as members of the workspace rooted at `Cargo.toml`, sharing the `mino-common`
  crate; shell is used only where it is required (see "Implementation language" in the README).
- A real external tool is always run with its own argument vector (`std::process::Command`): never build a shell
  command line to run it, even for a value you believe is already safe.
- Keep new dependencies out of the binaries that ship inside the ISO (`mino-common` and everything under
  `/usr/local/bin`, plus `mino-xinit`): they should need nothing beyond Rust's standard library, so an installed
  system never needs anything beyond glibc to run them. `png2ansi` is the one exception (the `image` crate): it is a
  host-side tool, never shipped in the ISO.
- Everything the system prints is **English**. Other languages are handled by `mino-lang`, not by translating programs.
- Keep it small and Arch-like (KISS): the target is x86-64 baseline hardware (Athlon II / Core 2 Duo, 1-4 GB RAM,
  HDD). Anything heavy needs a lightweight fallback (see `mino-terminal`).
- New third-party files need a license entry in `NOTICE.md`.
- Add `// SPDX-License-Identifier: MIT` to new source files.
- Be honest in the README: say what was tested and what was not.

## Reporting bugs

Open an issue with: your hardware (CPU, RAM, GPU, BIOS/UEFI), the command you ran, and the last 30 lines of the output.
