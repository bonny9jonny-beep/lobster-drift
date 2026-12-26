-- An eye that looks at the pointer and blinks.
-- Everything is drawn each frame from `ctx`; `ctx.state` keeps values between frames.

local SCLERA = "#f4f1ea"
local IRIS = "#3a7bd5"
local PUPIL = "#0b0f1a"
local SHINE = "#ffffff"
local LID = "#0a0a12"   -- same as the background: the lids "close" over the eye

local function clamp(v, lo, hi)
  if v < lo then return lo elseif v > hi then return hi end
  return v
end

-- 0 = open, 1 = closed; a blink takes about 0.18 s.
local function blink_amount(ctx, every)
  local s = ctx.state
  if s.blink_at == nil then s.blink_at = 1.5 end
  if ctx.time >= s.blink_at then
    s.blink_start = ctx.time
    s.blink_at = ctx.time + every * (0.7 + 0.6 * draw.hash(math.floor(ctx.time * 10), 3))
  end
  local t = (ctx.time - (s.blink_start or -10)) / 0.18
  if t < 0 or t > 1 then return 0 end
  return math.sin(t * math.pi)
end

function on_frame(ctx)
  local r = ctx.settings.radius or 150
  local cx, cy = ctx.width / 2, ctx.height / 2
  local s = ctx.state

  -- Where to look: the pointer when it is known, otherwise a slow wander.
  local tx, ty
  if ctx.cursor.visible then
    tx, ty = ctx.cursor.x, ctx.cursor.y
  else
    tx = cx + math.cos(ctx.time * 0.6) * r * 2.2
    ty = cy + math.sin(ctx.time * 0.9) * r * 0.8
  end

  -- Offset of the iris, kept inside the white of the eye, and eased so it never snaps.
  local dx, dy = tx - cx, ty - cy
  local dist = math.sqrt(dx * dx + dy * dy)
  local max_off = r * 0.38
  local k = dist > 0 and math.min(1, max_off / dist) or 0
  s.ox = (s.ox or 0) + (dx * k - (s.ox or 0)) * math.min(1, ctx.dt * 12)
  s.oy = (s.oy or 0) + (dy * k - (s.oy or 0)) * math.min(1, ctx.dt * 12)
  local ox, oy = s.ox, s.oy

  -- Eye: white, iris, pupil, a small shine that stays in the same place.
  draw.circle{ x = cx, y = cy, r = r, color = SCLERA }
  draw.circle{ x = cx + ox, y = cy + oy, r = r * 0.46, color = IRIS }
  draw.circle{ x = cx + ox, y = cy + oy, r = r * 0.20, color = PUPIL }
  draw.circle{ x = cx + ox + r * 0.14, y = cy + oy - r * 0.14, r = r * 0.07, color = SHINE, alpha = 0.9 }

  -- Eyelids: two rounded bars that close towards the middle.
  local closed = blink_amount(ctx, ctx.settings.blink_every or 4.0)
  if closed > 0 then
    local lid_h = r * 1.25
    local travel = lid_h * closed
    draw.rect{ x = cx - r * 1.3, y = cy - r * 1.3, w = r * 2.6, h = lid_h - travel + travel * 0.2, radius = r * 0.5, color = LID }
    draw.rect{ x = cx - r * 1.3, y = cy + r * 1.3 - lid_h + travel - travel * 0.2, w = r * 2.6, h = lid_h - travel + travel * 0.2, radius = r * 0.5, color = LID }
  end
end
