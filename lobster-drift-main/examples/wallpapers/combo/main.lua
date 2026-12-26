-- Layers: the background is a looping folder of frames (set in manifest.toml) that the script
-- sways gently; a glow and an ASCII eye sit on top, and a caption at the bottom.

local W, H = 31, 13
local INK = "#e8f7ff"

local function eye_rows(px, py)
  local rows = {}
  for y = 1, H do
    local line = {}
    local ny = (y - (H + 1) / 2) / (H / 2) * 1.8
    for x = 1, W do
      local nx = (x - (W + 1) / 2) / (W / 2)
      local d = math.sqrt(nx * nx + ny * ny)
      local ch = " "
      if d < 0.98 then ch = "." end
      local ix, iy = nx - px * 0.3, ny - py * 0.3
      local di = math.sqrt(ix * ix + iy * iy)
      if d < 0.98 and di < 0.42 then ch = "*" end
      if d < 0.98 and di < 0.16 then ch = "#" end
      line[x] = ch
    end
    rows[y] = table.concat(line)
  end
  return rows
end

function on_frame(ctx)
  -- A slow sway of the whole background (pixels), so the video is never static.
  background.pan{ x = math.sin(ctx.time * 0.25) * 24, y = math.cos(ctx.time * 0.2) * 14 }

  -- A soft glow that breathes, drawn with transparency on the video.
  local pulse = 0.5 + 0.5 * math.sin(ctx.time * 1.4)
  draw.circle{ x = ctx.width / 2, y = ctx.height / 2, r = 260 + 20 * pulse,
               color = ctx.settings.glow, alpha = 0.10 + 0.05 * pulse, z = 1 }

  -- The ASCII eye, above the glow. It follows the pointer when it is known.
  local px, py = 0, 0
  if ctx.cursor.visible then
    px = (ctx.cursor.x / ctx.width) * 2 - 1
    py = (ctx.cursor.y / ctx.height) * 2 - 1
  else
    px = math.cos(ctx.time * 0.7) * 0.7
    py = math.sin(ctx.time * 0.5) * 0.5
  end
  local cell = 24
  local gw, gh = W * cell * 0.6, H * cell * 1.2
  local x, y = (ctx.width - gw) / 2, (ctx.height - gh) / 2
  local glitch = {
    intensity = 0.05 + 0.25 * draw.hash(math.floor(ctx.time * 3), 1),
    shift = 5, split = 2, seed = math.floor(ctx.time * 10),
  }
  draw.ascii{ x = x, y = y, cell = cell, rows = eye_rows(px, py), color = INK, glitch = glitch, z = 2 }

  -- A caption, with a little counter so you can see it run.
  local caption = string.format("loop %02d", math.floor(ctx.time) % 100)
  draw.text{ x = (ctx.width - #caption * 0.6 * 15) / 2, y = y + gh + 16, size = 15, text = caption,
             color = "#ffffff", alpha = 0.7, z = 3 }
end
