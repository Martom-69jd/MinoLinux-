-- SPDX-License-Identifier: MIT
-- mino_util: small helpers shared by the MinoLinux Lua scripts. Lua 5.4, standard library only:
-- the standard library has no process or directory API, so system work goes through os.execute / io.popen.
-- os.execute returns (true, "exit", code) only since Lua 5.2 and integer/utf8 features need 5.3
if _VERSION < "Lua 5.3" then
  error("mino_util: Lua 5.3 or newer is required (found " .. _VERSION .. "); Arch ships Lua 5.4 as 'lua'", 0)
end

local U = {}

-- quote a string for /bin/sh
function U.shq(s)
  return "'" .. (tostring(s):gsub("'", "'\\''")) .. "'"
end

-- quote every element of a list and join them with spaces (with a leading space when not empty)
function U.shq_list(list)
  local out = {}
  for _, a in ipairs(list) do out[#out + 1] = " " .. U.shq(a) end
  return table.concat(out)
end

-- run a shell command; returns ok (boolean), exit code
function U.run(cmd)
  io.stdout:flush()
  local ok, how, code = os.execute(cmd)
  if how == "signal" then return false, 128 + code end
  return ok == true, code
end

-- run a command and capture its standard output (trailing newlines removed); returns text, ok
function U.capture(cmd)
  local p = io.popen(cmd, "r")
  if not p then return "", false end
  local out = p:read("a") or ""
  local ok = p:close()
  return (out:gsub("\n+$", "")), ok == true
end

function U.have(cmd) return (U.run("command -v " .. cmd .. " >/dev/null 2>&1")) end
function U.exists(path) return (U.run("test -e " .. U.shq(path))) end
function U.is_file(path) return (U.run("test -f " .. U.shq(path))) end
function U.is_dir(path) return (U.run("test -d " .. U.shq(path))) end
function U.mkdir_p(path) return (U.run("mkdir -p " .. U.shq(path))) end

function U.dirname(path) return path:match("^(.*)/[^/]*$") or "." end

function U.read(path)
  local f = io.open(path, "rb")
  if not f then return nil end
  local s = f:read("a")
  f:close()
  return s
end

function U.write(path, s)
  local f, err = io.open(path, "wb")
  if not f then return nil, err end
  f:write(s)
  f:close()
  return true
end

function U.append(path, s)
  local f, err = io.open(path, "ab")
  if not f then return nil, err end
  f:write(s)
  f:close()
  return true
end

-- create the file when it does not exist
function U.touch(path)
  if not U.is_file(path) then U.write(path, "") end
end

-- read a text file into a list of lines; returns lines, ends_with_newline (nil when the file is missing)
function U.read_lines(path)
  local s = U.read(path)
  if not s then return nil end
  if s == "" then return {}, true end
  local final_nl = s:sub(-1) == "\n"
  local lines = {}
  for line in (final_nl and s or s .. "\n"):gmatch("([^\n]*)\n") do lines[#lines + 1] = line end
  return lines, final_nl
end

function U.write_lines(path, lines, final_nl)
  local s = table.concat(lines, "\n")
  if #lines > 0 and final_nl then s = s .. "\n" end
  return U.write(path, s)
end

-- value of an environment variable; empty counts as unset (like ${VAR:-default} in the shell)
function U.getenv(name, default)
  local v = os.getenv(name)
  if v == nil or v == "" then return default end
  return v
end

-- plain (non-pattern) test: does s start with prefix?
function U.starts_with(s, prefix) return s:sub(1, #prefix) == prefix end

function U.contains(s, needle) return s:find(needle, 1, true) ~= nil end

-- replace every plain occurrence of a with b
function U.replace_all(s, a, b)
  local out, pos = {}, 1
  while true do
    local i, j = s:find(a, pos, true)
    if not i then break end
    out[#out + 1] = s:sub(pos, i - 1)
    out[#out + 1] = b
    pos = j + 1
  end
  out[#out + 1] = s:sub(pos)
  return table.concat(out)
end

-- package names from a list file: comments (#...) and blank lines removed
function U.package_list(path)
  local names = {}
  for _, line in ipairs(U.read_lines(path) or {}) do
    local name = line:gsub("#.*", ""):match("^%s*(.-)%s*$")
    if name ~= "" then names[#names + 1] = name end
  end
  return names
end

-- files below the given directories (missing directories are ignored)
function U.find_files(dirs)
  local files = {}
  for _, d in ipairs(dirs) do
    local out = U.capture("find " .. U.shq(d) .. " -type f 2>/dev/null | sort")
    for f in out:gmatch("[^\n]+") do files[#files + 1] = f end
  end
  return files
end

-- logger with a program prefix: die() exits with status 1, warn() only prints
function U.logger(prog)
  local L = {}
  function L.die(msg)
    io.stdout:flush()
    io.stderr:write(prog, ": ", msg, "\n")
    os.exit(1, true)
  end
  function L.warn(msg)
    io.stdout:flush()
    io.stderr:write(prog, ": warning: ", msg, "\n")
  end
  return L
end

function U.exit(code)
  io.stdout:flush()
  os.exit(code, true)
end

return U
