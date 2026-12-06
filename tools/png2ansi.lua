#!/usr/bin/env lua
-- SPDX-License-Identifier: MIT
-- png2ansi.lua: turn a picture into a colour terminal logo for fastfetch, neofetch and screenfetch.
--
--   lua tools/png2ansi.lua my.png overlay/airootfs/usr/share/mino/logo.ansi \
--       --screenfetch overlay/airootfs/usr/share/mino/logo.screenfetch
--
-- One terminal cell shows two vertically stacked pixels (half blocks, 24-bit colour), so a 40x40 pixel
-- picture becomes 40 columns x 20 rows. Lua has no image decoder, so the picture is read with ImageMagick
-- (pacman -S imagemagick; the `magick` or the older `convert` command).
--
-- Options:
--   --width N        logo width in columns (default 40)
--   --frame N        pixels of a border to cut off all four sides first (default 0)
--   --bg auto|R,G,B|none
--                    background to make transparent by flood fill from the corners (default auto = the most
--                    common corner colour after --frame; 'none' keeps the picture as is)
--   --colors N       reduce to the N most common distinct colours (default 7; 0 = no reduction)
--   --screenfetch P  also write a screenfetch art script to P
--   --name TEXT      OS name shown by screenfetch (default "MinoLinux (Arch-based)")
--
-- Downscaling takes the most common colour of each block (thin dark outlines are given extra weight),
-- which keeps flat illustrations crisp instead of blurring them.

local function script_dir()
  local d = (arg[0] or "."):match("^(.*)/[^/]*$") or "."
  local p = io.popen("cd '" .. d:gsub("'", "'\\''") .. "' && pwd")
  local abs = p:read("l")
  p:close()
  return abs or d
end
package.path = script_dir() .. "/../overlay/airootfs/usr/share/mino/lua/?.lua;/usr/share/mino/lua/?.lua;" .. package.path
local U = require("mino_util")
local shq = U.shq

local function die(text)
  io.stderr:write("png2ansi: ", text, "\n")
  U.exit(1)
end

-- ---------- command line ----------
local opts = { width = 40, frame = 0, bg = "auto", colors = 7, name = "MinoLinux (Arch-based)" }
local positional = {}
do
  local VALUE_OPTS = { width = true, frame = true, bg = true, colors = true, screenfetch = true, name = true }
  local i = 1
  while i <= #arg do
    local a = arg[i]
    if a == "-h" or a == "--help" then
      local f = io.open(arg[0], "r")
      local started = false
      for line in f:lines() do
        if line:sub(1, 2) == "--" then
          started = true
          if not line:find("SPDX-License-Identifier", 1, true) then print((line:gsub("^%-%- ?", ""))) end
        elseif started then
          break
        end
      end
      f:close()
      U.exit(0)
    end
    local key, val = a:match("^%-%-([%w%-]+)=(.*)$")
    if not key then key = a:match("^%-%-([%w%-]+)$") end
    if key then
      if not VALUE_OPTS[key] then die("unknown option: " .. a) end
      if val == nil then
        i = i + 1
        val = arg[i]
        if val == nil then die("option --" .. key .. " needs a value") end
      end
      if key == "width" or key == "frame" or key == "colors" then
        opts[key] = math.tointeger(tonumber(val)) or die("--" .. key .. " needs an integer, got '" .. val .. "'")
      else
        opts[key] = val
      end
    else
      positional[#positional + 1] = a
    end
    i = i + 1
  end
end
if #positional ~= 2 then die("usage: png2ansi.lua SRC DST [options]   (see --help)") end
local src, dst = positional[1], positional[2]
if opts.width < 1 then die("--width must be at least 1") end

-- ---------- load the picture through ImageMagick ----------
local IM, IDENTIFY
if U.have("magick") then IM, IDENTIFY = "magick", "magick identify"
elseif U.have("convert") then IM, IDENTIFY = "convert", "identify"
else die("ImageMagick not found (pacman -S imagemagick)") end

local w, h = U.capture(IDENTIFY .. " -format '%w %h' " .. shq(src .. "[0]") .. " 2>/dev/null"):match("^(%d+) (%d+)")
if not w then die("cannot read the picture: " .. src) end
w, h = tonumber(w), tonumber(h)
local pipe = io.popen(IM .. " " .. shq(src .. "[0]") .. " -alpha on -depth 8 rgba:- 2>/dev/null", "r")
local data = pipe:read("a")
pipe:close()
if #data ~= w * h * 4 then die("unexpected pixel data size from ImageMagick") end

-- planar copies: R[i], G[i], B[i], A[i] for pixel i = y * width + x + 1
local R, G, B, A = {}, {}, {}, {}
for i = 0, w * h - 1 do
  R[i + 1], G[i + 1], B[i + 1], A[i + 1] = data:byte(i * 4 + 1, i * 4 + 4)
end
data = nil -- luacheck: ignore

local function crop(x0, y0, x1, y1) -- half-open ranges, 0-based
  local nw, nh = x1 - x0, y1 - y0
  local r, g, b, a = {}, {}, {}, {}
  local k = 1
  for y = y0, y1 - 1 do
    for x = x0, x1 - 1 do
      local i = y * w + x + 1
      r[k], g[k], b[k], a[k] = R[i], G[i], B[i], A[i]
      k = k + 1
    end
  end
  R, G, B, A, w, h = r, g, b, a, nw, nh
end

if opts.frame > 0 then
  if w <= 2 * opts.frame or h <= 2 * opts.frame then die("--frame is larger than the picture") end
  crop(opts.frame, opts.frame, w - opts.frame, h - opts.frame)
end

-- ---------- background removal ----------
local function pixel(x, y) -- 0-based
  local i = y * w + x + 1
  return R[i], G[i], B[i]
end

if opts.bg ~= "none" then
  local br, bgc, bb
  if opts.bg == "auto" then
    local corners = { { pixel(0, 0) }, { pixel(w - 1, 0) }, { pixel(0, h - 1) }, { pixel(w - 1, h - 1) } }
    local best, best_n = nil, 0
    for ci, c in ipairs(corners) do
      local n = 0
      for _, d in ipairs(corners) do
        if d[1] == c[1] and d[2] == c[2] and d[3] == c[3] then n = n + 1 end
      end
      if n > best_n then best, best_n = ci, n end -- the first corner wins a tie
    end
    br, bgc, bb = corners[best][1], corners[best][2], corners[best][3]
  else
    local r, g, b = opts.bg:match("^(%d+),(%d+),(%d+)$")
    if not r then die("--bg must be auto, none or R,G,B") end
    br, bgc, bb = tonumber(r), tonumber(g), tonumber(b)
  end
  local function close(i)
    return math.abs(R[i] - br) + math.abs(G[i] - bgc) + math.abs(B[i] - bb) <= 24
  end
  local mask, queue, qhead = {}, {}, 1
  for _, p in ipairs({ { 0, 0 }, { w - 1, 0 }, { 0, h - 1 }, { w - 1, h - 1 } }) do
    local i = p[2] * w + p[1] + 1
    if close(i) and not mask[i] then mask[i] = true; queue[#queue + 1] = i end
  end
  while qhead <= #queue do
    local i = queue[qhead]
    qhead = qhead + 1
    local x, y = (i - 1) % w, (i - 1) // w
    local function visit(nx, ny)
      if nx >= 0 and nx < w and ny >= 0 and ny < h then
        local j = ny * w + nx + 1
        if not mask[j] and close(j) then mask[j] = true; queue[#queue + 1] = j end
      end
    end
    visit(x + 1, y); visit(x - 1, y); visit(x, y + 1); visit(x, y - 1)
  end
  for i in pairs(mask) do A[i] = 0 end
end

local minx, maxx, miny, maxy
for y = 0, h - 1 do
  for x = 0, w - 1 do
    if A[y * w + x + 1] > 127 then
      if not minx or x < minx then minx = x end
      if not maxx or x > maxx then maxx = x end
      if not miny then miny = y end
      maxy = y
    end
  end
end
if not minx then die("nothing left after background removal") end
crop(minx, miny, maxx + 1, maxy + 1)
local src_w, src_h = w, h

-- ---------- sizes, palette ----------
local function round_half_even(x)
  local f = math.floor(x)
  local d = x - f
  if d < 0.5 then return f end
  if d > 0.5 then return f + 1 end
  if f % 2 == 0 then return f end
  return f + 1
end

local n_w = opts.width
local n_h = math.max(2, round_half_even(src_h * n_w / src_w))
n_h = n_h + n_h % 2 -- even number of pixel rows

local function pack(r, g, b) return r * 65536 + g * 256 + b end

local pal -- list of {r, g, b}
local function top_colors(n, min_dist)
  local count, first, order = {}, {}, {}
  for i = 1, src_w * src_h do
    if A[i] > 127 then
      local key = pack(R[i], G[i], B[i])
      if not count[key] then
        count[key] = 0
        order[#order + 1] = key
        first[key] = #order
      end
      count[key] = count[key] + 1
    end
  end
  table.sort(order, function(a, b)
    if count[a] ~= count[b] then return count[a] > count[b] end
    return first[a] < first[b]
  end)
  local out = {}
  for _, key in ipairs(order) do
    local c = { key // 65536, (key // 256) % 256, key % 256 }
    local far = true
    for _, p in ipairs(out) do
      local d = ((c[1] - p[1]) ^ 2 + (c[2] - p[2]) ^ 2 + (c[3] - p[3]) ^ 2) ^ 0.5
      if d <= min_dist then far = false; break end
    end
    if far then out[#out + 1] = c end
    if #out == n then break end
  end
  return out
end

local darkest
if opts.colors > 0 then
  pal = top_colors(opts.colors, 30)
  local best_sum
  for _, c in ipairs(pal) do
    local s = c[1] + c[2] + c[3]
    if not best_sum or s < best_sum then best_sum, darkest = s, pack(c[1], c[2], c[3]) end
  end
end

local function snap(r, g, b) -- packed colour of the nearest palette entry (or of the colour itself)
  if not pal then return pack(r, g, b) end
  local best, best_d
  for _, c in ipairs(pal) do
    local d = (c[1] - r) ^ 2 + (c[2] - g) ^ 2 + (c[3] - b) ^ 2
    if not best_d or d < best_d then best_d, best = d, pack(c[1], c[2], c[3]) end
  end
  return best
end

-- ---------- downscale: most common colour per block ----------
local function edges(total, n)
  local e, step = {}, total / n
  for i = 0, n do
    local v = i * step
    if i == n then v = total end
    e[i] = round_half_even(v)
  end
  return e
end
local ex, ey = edges(src_w, n_w), edges(src_h, n_h)

local grid = {}
for j = 0, n_h - 1 do
  grid[j] = {}
  local ya, yb = ey[j], math.min(math.max(ey[j + 1], ey[j] + 1), src_h)
  for i = 0, n_w - 1 do
    local xa, xb = ex[i], math.min(math.max(ex[i + 1], ex[i] + 1), src_w)
    local total, opaque = (yb - ya) * (xb - xa), 0
    if total > 0 then
      for y = ya, yb - 1 do
        for x = xa, xb - 1 do
          if A[y * src_w + x + 1] > 127 then opaque = opaque + 1 end
        end
      end
      if opaque / total >= 0.5 then
        local votes, order = {}, {}
        for y = ya, yb - 1 do
          for x = xa, xb - 1 do
            local k = y * src_w + x + 1
            if A[k] > 127 then
              local c = snap(R[k], G[k], B[k])
              if votes[c] == nil then votes[c] = 0; order[#order + 1] = c end
              votes[c] = votes[c] + ((c == darkest) and 1.6 or 1)
            end
          end
        end
        local best, best_v
        for _, c in ipairs(order) do
          if not best_v or votes[c] > best_v then best, best_v = c, votes[c] end
        end
        grid[j][i] = best
      end
    end
  end
end

-- ---------- ANSI rows ----------
local UPPER, LOWER = "\u{2580}", "\u{2584}"
local function rgb_params(prefix, c) return string.format("%s;2;%d;%d;%d", prefix, c // 65536, (c // 256) % 256, c % 256) end

local rows = {}
for y = 0, n_h - 1, 2 do
  local st_fg, st_bg, line = false, false, {} -- false stands for "default colour"
  for x = 0, n_w - 1 do
    local t, b = grid[y][x] or false, grid[y + 1][x] or false
    local ch, fg, bg
    if t and b then ch, fg, bg = UPPER, t, b
    elseif t then ch, fg, bg = UPPER, t, false
    elseif b then ch, fg, bg = LOWER, b, false
    else ch, fg, bg = " ", st_fg, false end
    local params = {}
    if fg ~= st_fg then params[#params + 1] = rgb_params("38", fg) end
    if bg ~= st_bg then params[#params + 1] = bg and rgb_params("48", bg) or "49" end
    if #params > 0 then line[#line + 1] = "\27[" .. table.concat(params, ";") .. "m" end
    line[#line + 1] = ch
    st_fg, st_bg = fg, bg
  end
  rows[#rows + 1] = table.concat(line) .. "\27[0m"
end
local ok, err = U.write(dst, table.concat(rows, "\n") .. "\n")
if not ok then die("cannot write " .. dst .. ": " .. tostring(err)) end

if opts.screenfetch then
  local gap = 2
  local out = {
    "# MinoLinux logo for screenfetch:  screenfetch -a /usr/share/mino/logo.screenfetch",
    '# Generated by tools/png2ansi.lua; each line = one logo row + "%s" (the info column).',
    'startline="0"',
    'distro_more="' .. opts.name .. '"',
    'logowidth="' .. (n_w + gap) .. '"',
    "fulloutput=(",
  }
  for i, r in ipairs(rows) do
    out[#out + 1] = '"' .. r .. string.rep(" ", gap) .. '%s"' .. (i == #rows and ")" or "")
  end
  ok, err = U.write(opts.screenfetch, table.concat(out, "\n") .. "\n")
  if not ok then die("cannot write " .. opts.screenfetch .. ": " .. tostring(err)) end
end

print(string.format("done: %d columns x %d rows, %s colours", n_w, #rows, pal and #pal or "all"))
print(string.format("neofetch: set _mino_w=%d in ~/.config/neofetch/config.conf", n_w))
