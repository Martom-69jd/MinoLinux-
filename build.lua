#!/usr/bin/env lua
-- SPDX-License-Identifier: MIT
-- Build the MinoLinux (Arch-based) live/install ISO on top of the stock releng profile from the archiso package.
-- Run as root on Arch Linux (or in an Arch container):   sudo ./build.lua      (needs the lua package)
-- Variables: KERNEL=linux-lts|linux|linux-zen   WORK=~/minolinux-work   OUT=~/minolinux-out
--            RELENG=/usr/share/archiso/configs/releng   PREPARE_ONLY=1   SKIP_PREFLIGHT=1

local function script_dir()
  local d = (arg[0] or "."):match("^(.*)/[^/]*$") or "."
  local p = io.popen("cd '" .. d:gsub("'", "'\\''") .. "' && pwd")
  local abs = p:read("l")
  p:close()
  return abs or d
end
local HERE = script_dir()
package.path = HERE .. "/overlay/airootfs/usr/share/mino/lua/?.lua;" .. package.path
local U = require("mino_util")
local shq = U.shq

local KERNEL = U.getenv("KERNEL", "linux-lts")
local RELENG = U.getenv("RELENG", "/usr/share/archiso/configs/releng")
local PREPARE_ONLY = U.getenv("PREPARE_ONLY", "") ~= ""
local SKIP_PREFLIGHT = U.getenv("SKIP_PREFLIGHT", "") ~= ""
local SUDO_USER = U.getenv("SUDO_USER", "")

-- Everything lives in the home folder of the real user by default (also when started with sudo)
local BUILD_USER = U.getenv("SUDO_USER", U.getenv("USER", "root"))
local passwd = U.capture("getent passwd " .. shq(BUILD_USER))
local USER_HOME = passwd:match("^[^:]*:[^:]*:[^:]*:[^:]*:[^:]*:([^:]*)")
if not USER_HOME or USER_HOME == "" then USER_HOME = os.getenv("HOME") or "" end
local WORK = U.getenv("WORK", USER_HOME .. "/minolinux-work")
local OUT = U.getenv("OUT", USER_HOME .. "/minolinux-out")
local P = WORK .. "/profile"
local A = P .. "/airootfs"

local function msg(text) print("\n==> " .. text) end
local function die(text)
  io.stdout:flush()
  io.stderr:write("Error: ", text, "\n")
  U.exit(1)
end
local function must(cmd, what)
  if not U.run(cmd) then die((what or "command failed") .. ": " .. cmd) end
end

if KERNEL ~= "linux" and KERNEL ~= "linux-lts" and KERNEL ~= "linux-zen" then
  die("KERNEL must be linux, linux-lts or linux-zen")
end
if WORK == "" or WORK == "/" then die("invalid WORK") end
if not PREPARE_ONLY then
  if U.capture("id -u") ~= "0" then die("run as root: sudo ./build.lua") end
  if not U.have("mkarchiso") then die("mkarchiso not found (pacman -S archiso)") end
end
if not U.is_dir(RELENG) then die("releng profile not found: " .. RELENG .. " (install the archiso package)") end

msg("Copying the releng profile -> " .. P)
U.mkdir_p(WORK)
must("rm -rf " .. shq(P))
must("cp -a " .. shq(RELENG) .. " " .. shq(P))

msg("Removing what is not needed from releng (ssh, systemd-networkd/resolved, iwd, zsh, speech, guest agents)")
must("find " .. shq(A .. "/etc") .. [[ \( -name 'iwd.service' -o -name 'sshd.service' -o -name 'systemd-network*' ]]
  .. [[-o -name 'systemd-resolved.service' -o -name 'livecd-*' -o -name 'qemu-guest-agent.service' ]]
  .. [[-o -name 'vboxservice.service' -o -name 'vmtoolsd.service' -o -name 'vmware-vmblock-fuse.service' ]]
  .. [[-o -name 'hv_*.service' \) -not -type d -delete]])
must("rm -rf " .. table.concat({
  shq(A .. "/etc/systemd/network"), shq(A .. "/etc/resolv.conf"), shq(A .. "/etc/ssh"), shq(A .. "/etc/zsh"),
  shq(A .. "/root/.zlogin"), shq(A .. "/root/.zshrc") }, " "))
do
  local lines, nl = U.read_lines(A .. "/etc/passwd")
  if lines then
    for i, l in ipairs(lines) do
      local a, b = l:find("/usr/bin/zsh", 1, true)
      if a then lines[i] = l:sub(1, a - 1) .. "/usr/bin/bash" .. l:sub(b + 1) end
    end
    U.write_lines(A .. "/etc/passwd", lines, nl)
  end
end

msg("Applying the overlay")
must("cp -a --remove-destination " .. shq(HERE .. "/overlay/airootfs/.") .. " " .. shq(A .. "/"))

msg("Package list (kernel: " .. KERNEL .. ")")
do
  local base = U.read(HERE .. "/packages.x86_64") or die("packages.x86_64 not found")
  local desktop = U.read(HERE .. "/overlay/airootfs/usr/share/mino/packages-desktop.txt") or ""
  base = base:gsub("@KERNEL@", function() return KERNEL end)
  U.write(P .. "/packages.x86_64", base .. "# --- desktop (packages-desktop.txt) ---\n" .. desktop)
end

-- apply fn(line) -> line to every line of a file; rewrite the file only when something changed
local function edit_file(path, fn)
  local lines, nl = U.read_lines(path)
  if not lines then return false end
  local changed = false
  for i, l in ipairs(lines) do
    local n = fn(l)
    if n ~= l then lines[i] = n; changed = true end
  end
  if changed then U.write_lines(path, lines, nl) end
  return changed
end

local BOOT_DIRS = { P .. "/syslinux", P .. "/efiboot", P .. "/grub" }

-- replace "vmlinuz-linux" when followed by whitespace or the end of the line
local function swap_vmlinuz(line)
  local out, pos = {}, 1
  while true do
    local i, j = line:find("vmlinuz-linux", pos, true)
    if not i then break end
    local nextc = line:sub(j + 1, j + 1)
    out[#out + 1] = line:sub(pos, i - 1)
    if nextc == "" or nextc:match("%s") then
      out[#out + 1] = "vmlinuz-" .. KERNEL
    else
      out[#out + 1] = "vmlinuz-linux"
    end
    pos = j + 1
  end
  out[#out + 1] = line:sub(pos)
  return table.concat(out)
end

if KERNEL ~= "linux" then
  msg("Switching boot loaders and the initramfs preset to " .. KERNEL)
  local preset = U.read(A .. "/etc/mkinitcpio.d/linux.preset")
  if not preset then
    die("releng has no airootfs/etc/mkinitcpio.d/linux.preset: the profile format changed, see the README")
  end
  preset = U.replace_all(preset, "vmlinuz-linux", "vmlinuz-" .. KERNEL)
  preset = U.replace_all(preset, "initramfs-linux", "initramfs-" .. KERNEL)
  U.write(A .. "/etc/mkinitcpio.d/" .. KERNEL .. ".preset", preset)
  U.run("rm -f " .. shq(A .. "/etc/mkinitcpio.d/linux.preset"))
  for _, f in ipairs(U.find_files(BOOT_DIRS)) do
    edit_file(f, function(l)
      return U.replace_all(swap_vmlinuz(l), "initramfs-linux.img", "initramfs-" .. KERNEL .. ".img")
    end)
  end
  print("Remaining mentions of the old kernel name (should be empty):")
  for _, f in ipairs(U.find_files(BOOT_DIRS)) do
    for n, l in ipairs(U.read_lines(f) or {}) do
      if swap_vmlinuz(l) ~= l or l:find("initramfs-linux.img", 1, true) then print(f .. ":" .. n .. ":" .. l) end
    end
  end
end

msg("Branding: MinoLinux in the boot menus (syslinux / systemd-boot / grub)")
for _, f in ipairs(U.find_files(BOOT_DIRS)) do
  edit_file(f, function(l) return U.replace_all(l, "Arch Linux", "MinoLinux") end)
end

msg("initramfs: removing the PXE hooks (network/NFS/NBD boot is not needed)")
do
  local f = A .. "/etc/mkinitcpio.conf.d/archiso.conf"
  if U.is_file(f) then
    edit_file(f, function(l) return (l:gsub("%sarchiso_pxe_[a-z_]+", "")) end)
    for n, l in ipairs(U.read_lines(f) or {}) do
      if l:sub(1, 5) == "HOOKS" then print(n .. ":" .. l) end
    end
  end
end

msg("profiledef.sh: image name, zstd squashfs compression (decompresses faster than xz on an old CPU)")
do
  local f = P .. "/profiledef.sh"
  edit_file(f, function(l)
    if U.starts_with(l, "iso_name=") then return 'iso_name="minolinux"' end
    if U.starts_with(l, 'iso_label="ARCH_') then return 'iso_label="MINO_' .. l:sub(#'iso_label="ARCH_' + 1) end
    if U.starts_with(l, "iso_application=") then return 'iso_application="MinoLinux live/install ISO"' end
    if U.starts_with(l, "iso_publisher=") then return 'iso_publisher="local build"' end
    if U.starts_with(l, "airootfs_image_tool_options=") then
      return "airootfs_image_tool_options=('-comp' 'zstd' '-Xcompression-level' '15' '-b' '1M')"
    end
    return l
  end)
  U.append(f, [[

file_permissions+=(
  ["/usr/local/bin/mino-install"]="0:0:755"
  ["/usr/local/bin/mino-lang"]="0:0:755"
  ["/usr/local/bin/neofetch"]="0:0:755"
  ["/usr/local/bin/screenfetch"]="0:0:755"
  ["/usr/local/bin/mino-terminal"]="0:0:755"
  ["/usr/local/bin/mino-files"]="0:0:755"
  ["/usr/local/bin/mino-session-setup"]="0:0:755"
  ["/usr/share/mino/skel/.xinitrc"]="0:0:755"
)
]])
  if not U.run("bash -n " .. shq(f)) then
    die("profiledef.sh does not pass bash -n after the edit (the releng format changed)")
  end
end

if PREPARE_ONLY then
  msg("Profile prepared: " .. P .. " (PREPARE_ONLY)")
  U.exit(0)
end

if not SKIP_PREFLIGHT then
  msg("Checking that every package exists in the repositories (pacman -Si, uses your system pacman.conf)")
  local missing = {}
  for _, pkg in ipairs(U.package_list(P .. "/packages.x86_64")) do
    if not U.run("pacman -Si " .. shq(pkg) .. " >/dev/null 2>&1") then missing[#missing + 1] = pkg end
  end
  if #missing > 0 then
    io.stderr:write("Not found: ", table.concat(missing, " "), "\n")
    io.stderr:write("Run pacman -Syu (stale databases?) or fix the package lists. Bypass: SKIP_PREFLIGHT=1\n")
    U.exit(1)
  end
end

msg("Building the ISO (mkarchiso)")
must("rm -rf " .. shq(WORK .. "/w"))
must("mkdir -p " .. shq(OUT))
must("mkarchiso -v -w " .. shq(WORK .. "/w") .. " -o " .. shq(OUT) .. " " .. shq(P), "mkarchiso failed")

msg("Done")
U.run("ls -lh " .. shq(OUT) .. "/*.iso")
U.run("cd " .. shq(OUT) .. " && sha256sum ./*.iso | tee SHA256SUMS")
U.run("rm -rf " .. shq(WORK .. "/w")) -- frees several GB in the home folder
if SUDO_USER ~= "" then U.run("chown -R " .. shq(SUDO_USER .. ":") .. " " .. shq(OUT) .. " " .. shq(WORK)) end
print("ISO saved in: " .. OUT)
