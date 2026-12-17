-- ─────────────────────────────────────────────────────────────────────────
-- Lobster Drift (Rust) — Hyprland configuration snippet (Lua config, Hyprland 0.55+)
--
-- Link this file into ~/.config/hypr and require it from hyprland.lua:
--     ln -s /path/to/lobster/deploy/lobster-hyprland.lua ~/.config/hypr/lobster.lua
--     require("lobster")
-- ─────────────────────────────────────────────────────────────────────────

-- lobsterd is started by the systemd user unit (deploy/lobsterd.service); do not
-- also exec it here (a second launcher orphaned a duplicate desktop layer).

-- ── Blur Rules for Layer Surfaces ─────────────────────────────────────────
-- Only card-sized surfaces are blurred. lobster-scrim (full-screen dim),
-- lobster-desktop, lobster-desktop-edit and lobster-wallpaper must stay un-blurred.
hl.layer_rule({
    match = { namespace = "^(lobster-modal|lobster-notification|lobster-osd)$" },
    blur = true,
    ignore_alpha = 0.01,
})

-- ── Shell Keybindings ────────────────────────────────────────────────────
local binds = {
    { "SUPER + space",         "lobster-ctl launcher toggle" },
    { "SUPER + SHIFT + space", "lobster-ctl search toggle" },
    { "SUPER + ALT + W",       "lobster-ctl wallpaper toggle" },
    { "SUPER + ALT + V",       "lobster-ctl clipboard toggle" },
    { "Print",                 "lobster-ctl screenshot toggle" },
    { "SHIFT + Print",         "lobster-ctl screenshot screen" },
    { "SUPER + SHIFT + R",     "lobster-ctl screenshot record" },
    { "SUPER + ALT + E",       "lobster-ctl emoji toggle" },
    { "SUPER + ALT + C",       "lobster-ctl colorpicker toggle" },
    { "SUPER + ALT + N",       "lobster-ctl notif toggle" },
    { "SUPER + ALT + comma",   "lobster-ctl settings toggle" },
    { "SUPER + ALT + P",       "lobster-ctl power toggle" },
    { "SUPER + ALT + slash",   "lobster-ctl keybinds toggle" },
    { "SUPER + ALT + Delete",  "lobster-ctl lock lock" },
}
for _, b in ipairs(binds) do
    hl.bind(b[1], hl.dsp.exec_cmd(b[2]))
end

-- ── Hardware OSD ─────────────────────────────────────────────────────────
-- Repeat while held, and keep working while the screen is locked.
local osd = {
    { "XF86AudioRaiseVolume",  "lobster-ctl osd volume +5" },
    { "XF86AudioLowerVolume",  "lobster-ctl osd volume -5" },
    { "XF86MonBrightnessUp",   "lobster-ctl osd brightness +5" },
    { "XF86MonBrightnessDown", "lobster-ctl osd brightness -5" },
}
for _, b in ipairs(osd) do
    hl.bind(b[1], hl.dsp.exec_cmd(b[2]), { locked = true, repeating = true })
end
