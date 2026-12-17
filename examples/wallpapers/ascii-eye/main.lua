-- ASCII eye. The grid is rebuilt every frame from the pointer position; fast movement and
-- occasional bursts make rows shift and split, like a bad signal.

local W, H = 41, 17
local INK = "#9dffb0"
local ACCENT = "#ff3d7f"

local function eye_rows(px, py, closed)
  local rows = {}
  for y = 1, H do
    local line = {}
    local ny = (y - (H + 1) / 2) / (H / 2) * 1.8
    for x = 1, W do
      local nx = (x - (W + 1) / 2) / (W / 2)
      local d = math.sqrt(nx * nx + ny * ny)
      local ch = " "
      if d < 0.98 then ch = "." end
      if d > 0.82 and d < 0.98 then ch = "~" end
      local ix, iy = nx - px * 0.35, ny - py * 0.35
      local di = math.sqrt(ix * ix + iy * iy)
      if d < 0.98 and di < 0.45 then ch = "o" end
      if d < 0.98 and di < 0.2 then ch = "@" end
      if closed > 0.5 and d < 0.98 then
        ch = (math.abs(ny) < 0.12) and "-" or " "
      end
      line[x] = ch
    end
    rows[y] = table.concat(line)
  end
  return rows
end

function on_init(ctx)
  ctx.state.last_x = ctx.cursor.x or 0
  ctx.state.last_y = ctx.cursor.y or 0
  ctx.state.speed = 0
  ctx.state.blink_at = 2.5
  ctx.state.burst_until = -1
end

function on_frame(ctx)
  local s = ctx.state
  local settings = ctx.settings

  -- How fast the pointer moves, smoothed; fast movement makes the glitch stronger.
  local cx, cy = ctx.cursor.x or s.last_x, ctx.cursor.y or s.last_y
  if ctx.dt > 0 then
    local v = math.sqrt((cx - s.last_x) ^ 2 + (cy - s.last_y) ^ 2) / ctx.dt
    s.speed = s.speed + (v - s.speed) * math.min(1, ctx.dt * 6)
  end
  s.last_x, s.last_y = cx, cy

  -- Where the pupil points, in -1..1 around the centre of the screen.
  local px, py
  if ctx.cursor.visible then
    px = (cx / ctx.width) * 2 - 1
    py = (cy / ctx.height) * 2 - 1
  else
    px = math.cos(ctx.time * 0.7) * 0.8
    py = math.sin(ctx.time * 0.5) * 0.6
  end
  px = math.max(-1, math.min(1, px))
  py = math.max(-1, math.min(1, py))

  -- Blink every few seconds.
  local closed = 0
  if ctx.time >= s.blink_at then
    s.blink_start = ctx.time
    s.blink_at = ctx.time + 3.5 + draw.hash(math.floor(ctx.time), 9) * 2
  end
  if s.blink_start and ctx.time - s.blink_start < 0.2 then closed = 1 end

  -- Glitch: intensity from speed, plus a burst every few seconds.
  local glitch = nil
  if settings.glitch then
    local intensity = math.min(0.6, s.speed * 0.0015)
    if ctx.time >= s.burst_until and draw.hash(math.floor(ctx.time * 2), 5) > 0.93 then
      s.burst_until = ctx.time + 0.12
    end
    if ctx.time < s.burst_until then intensity = math.max(intensity, 0.7) end
    glitch = {
      intensity = intensity,
      shift = 6 + 10 * intensity,
      split = 1 + 4 * intensity,
      seed = math.floor(ctx.time * 12),
    }
  end

  local cell = settings.cell or 22
  local grid_w = W * cell * 0.6
  local grid_h = H * cell * 1.2
  local x = (ctx.width - grid_w) / 2
  local y = (ctx.height - grid_h) / 2

  draw.ascii{ x = x, y = y, cell = cell, rows = eye_rows(px, py, closed), color = INK, glitch = glitch }
  local caption = "look at me"
  draw.text{ x = (ctx.width - #caption * 0.6 * 14) / 2, y = y + grid_h + 12, size = 14, text = caption, color = ACCENT, alpha = 0.8 }
end
