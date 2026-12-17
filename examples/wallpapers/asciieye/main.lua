-- asciieye: the gothic eye from excepterr/asciieye (MIT), ported to a Lobster Drift wallpaper.
--
-- The shading (sphere raycast, iris patterns, eyelids, glints, ASCII mapping) is native code:
-- `draw.eye` (see lobster-wallpaper's eye.rs). This script does what upstream does in
-- `step_physics`: the gaze follows the pointer with spring-damped inertia and micro-saccades, the
-- pupil reacts to proximity, the lids blink, and fast pointer movement makes the ink glitch.
--
-- Coordinates: driftwm reports the pointer in screen pixels with Y pointing DOWN (`driftwm msg cursor`),
-- and eye.rs uses the same convention: a positive pitch looks down the screen. So the pointer is mapped
-- to -1..1 with x to the right and y down, and pitch is positive when the pointer is below the eye.
-- Wallpapers receive no clicks, so upstream's click effects are not used.

local THEMES = {
  blood   = { iris = "#ff1e29", vein = "#ff1f1a", env = "#ff2630", pat = "#fff2f5" },
  emerald = { iris = "#40ff73", vein = "#33f373", env = "#40ff73", pat = "#ccffe0" },
  ice     = { iris = "#73bfff", vein = "#73bfff", env = "#73bfff", pat = "#d9f2ff" },
  ash     = { iris = "#d9d9e0", vein = "#cccce0", env = "#d9d9e0", pat = "#ffffff" },
}

-- Upstream defaults (config.rs).
local STIFFNESS, DAMPING, SACCADE = 78.0, 14.5, 1.0
local LID_BASE, PUPIL = 0.72, 1.0
local BLINK_EVERY, BLINK_TIME = 4.0, 0.18
local CELL_ASPECT = 0.6   -- glyph width / height, as upstream's cell_w / cell_h

local function clamp(v, lo, hi)
  if v < lo then return lo elseif v > hi then return hi end
  return v
end

function on_init(ctx)
  local s = ctx.state
  s.yaw, s.pitch, s.vyaw, s.vpitch = 0, 0, 0, 0
  s.pupil_scale = 1.0
  s.blink_at = 1.5
  s.blink_start = -10
  s.last_x, s.last_y = ctx.width / 2, ctx.height / 2
  s.speed = 0
  s.burst_until = -1
end

-- Blink curve: 0 open, 1 closed, about 0.18 s long, roughly every BLINK_EVERY seconds.
local function blink_amount(ctx)
  local s = ctx.state
  if ctx.time >= s.blink_at then
    s.blink_start = ctx.time
    s.blink_at = ctx.time + BLINK_EVERY * (0.7 + 0.6 * draw.hash(math.floor(ctx.time * 10), 3))
  end
  local t = (ctx.time - s.blink_start) / BLINK_TIME
  if t < 0 or t > 1 then return 0 end
  return math.sin(t * math.pi)
end

function on_frame(ctx)
  local s = ctx.state
  local set = ctx.settings
  local theme = THEMES[set.theme] or THEMES.blood
  local t = ctx.time
  local dt = math.min(ctx.dt, 1 / 30)   -- large steps would make the spring unstable

  -- Pointer in -1..1; when it is unknown, the eye wanders slowly.
  local mx, my
  if ctx.cursor.visible then
    mx = (ctx.cursor.x / ctx.width) * 2 - 1
    my = (ctx.cursor.y / ctx.height) * 2 - 1   -- Y down, as the pointer and eye.rs use it
  else
    mx = math.cos(t * 0.5) * 0.6
    my = math.sin(t * 0.37) * 0.4
  end

  -- step_physics: targets, saccades, damped springs.
  local sx = (0.014 * math.sin(t * 7.3) + 0.008 * math.cos(t * 17.1)) * SACCADE
  local sy = (0.010 * math.cos(t * 6.1) + 0.006 * math.sin(t * 14.9)) * SACCADE
  local dy = clamp(mx * 0.56 + sx, -0.62, 0.62)
  local dp = clamp(my * 0.44 + sy, -0.46, 0.46)
  s.vyaw = s.vyaw + ((dy - s.yaw) * STIFFNESS - s.vyaw * DAMPING) * dt
  s.vpitch = s.vpitch + ((dp - s.pitch) * STIFFNESS - s.vpitch * DAMPING) * dt
  s.yaw = s.yaw + s.vyaw * dt
  s.pitch = s.pitch + s.vpitch * dt

  -- Proximity to the pointer: the pupil contracts and the threat rises.
  local dist = math.sqrt(mx * mx + my * my)
  local prox = clamp(1 - dist / 0.85, 0, 1)
  local threat = clamp(prox * 0.85, 0, 1.6)
  local target = clamp((1.12 - 0.46 * prox) * PUPIL, 0.35, 2.2)
  s.pupil_scale = s.pupil_scale + (target - s.pupil_scale) * math.min(dt * 11, 1)
  local lid = clamp((LID_BASE - 0.06 * prox) * (1 - blink_amount(ctx)), 0.02, 0.95)

  -- Pointer speed drives the glitch, with a burst now and then.
  local cx, cy = ctx.cursor.x or s.last_x, ctx.cursor.y or s.last_y
  if ctx.dt > 0 then
    local v = math.sqrt((cx - s.last_x) ^ 2 + (cy - s.last_y) ^ 2) / ctx.dt
    s.speed = s.speed + (v - s.speed) * math.min(1, ctx.dt * 6)
  end
  s.last_x, s.last_y = cx, cy
  local glitch = 0
  if set.glitch then
    glitch = math.min(0.6, s.speed * 0.0015)
    if t >= s.burst_until and draw.hash(math.floor(t * 2), 5) > 0.95 then
      s.burst_until = t + 0.12
    end
    if t < s.burst_until then glitch = math.max(glitch, 0.7) end
  end

  -- The grid: `rows` rows, columns set so that a glyph keeps upstream's aspect.
  local rows = math.floor(set.rows or 56)
  local cols = math.floor(ctx.width * rows / (CELL_ASPECT * ctx.height))

  draw.eye{
    x = 0, y = 0, w = ctx.width, h = ctx.height,
    cols = cols, rows = rows, cell_aspect = CELL_ASPECT,
    yaw = s.yaw, pitch = s.pitch, pupil = s.pupil_scale, lid = lid, threat = threat,
    pattern = set.pattern or 0,
    iris = theme.iris, vein = theme.vein, env = theme.env, pat_color = theme.pat,
    grain = set.grain or 1.0, vignette = set.vignette or 0.25,
    glitch = glitch, glitch_seed = math.floor(t * 12),
  }
end
