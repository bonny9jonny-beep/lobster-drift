//! Settings rows definitions, split by tab.
//!
//! Each `rows_tabN()` returns the [`Row`]s for one Settings tab. The main [`rows()`]
//! concatenates them in tab order.

use crate::desktop::clock_faces::Face;
use crate::desktop::layout::WidgetId;
use crate::desktop::styles;
use crate::settings_previews::Kind;
use crate::uikit::{self, ButtonKind};

use crate::settings::{
    always, app_choices, add_app_shortcut, bar_style_shown, corner_actions,
    heading, lock_theme_options, note, preview, selected_widget, shortcut_pills,
    shortcut_pills_get, shortcut_pills_set, shown_theme, sound_options, valid_hhmm, valid_time,
    widget_has_font, widget_searching, widget_shown, Action, Control, Row, WIDGET_ORDER,
    WIDGET_SEL, WIDGETS_TAB, DEPTH_STATUS_ROW, VIDEO_WALLPAPER_ROW, WALLPAPER_DAEMON_ROW,
    NOTIFICATION_SOUND_ROW, THEME_FILTER_NOTE, history_options, switcher_check, CHARGE_LIMIT,
    SWITCHER_ROW, SWITCHER_STATUS,
};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn rows() -> Vec<Row> {
    let mut out = Vec::new();
    out.extend(rows_tab0());
    out.extend(rows_tab1());
    out.extend(rows_tab2());
    out.extend(rows_tab3());
    out.extend(rows_tab4());
    out.extend(rows_tab5());
    out.extend(rows_tab6());
    out.extend(rows_tab7());
    out.extend(rows_tab8());
    out.extend(rows_tab9());
    out.extend(rows_tab10());
    out.extend(rows_tab11());
    out.extend(rows_tab12());
    out.extend(rows_tab13());
    out.extend(rows_tab14());
    out.extend(rows_tab15());
    out.extend(rows_tab16());
    out.extend(rows_tab17());
    out.extend(rows_tab18());
    out
}

fn window_shaders() -> bool {
    lobster_common::compositor::capabilities().has_shaders
}

fn window_physics() -> bool {
    lobster_common::compositor::capabilities().has_window_physics
}

fn window_color() -> bool {
    lobster_common::compositor::capabilities().has_color_controls
}

fn window_checking() -> bool {
    lobster_common::driftwm::available()
        && lobster_common::compositor::probe_state() == lobster_common::compositor::ProbeState::Unknown
}

fn window_unavailable() -> bool {
    lobster_common::driftwm::available()
        && lobster_common::compositor::probe_state() == lobster_common::compositor::ProbeState::Unavailable
}

fn window_empty() -> bool {
    lobster_common::driftwm::available()
        && lobster_common::compositor::probe_state() == lobster_common::compositor::ProbeState::Ready
        && !lobster_common::compositor::window_effects_available()
}

fn window_section() -> bool {
    lobster_common::compositor::window_effects_available()
        || window_checking()
        || window_unavailable()
        || window_empty()
}

fn rows_tab0() -> Vec<Row> {
    use Control::*;
    vec![
        heading(0, "Colours"),
        preview(0, Kind::Palette, always),
        Row { tab: 0, title: "Theme", subtitle: "Colours for Lobster Drift and the apps your matugen templates cover. From wallpaper follows the wallpaper; the other themes keep their own colours until you change the wallpaper.", visible: always,
            control: Combo { options: |_| lobster_common::wallpaper::theme_options(), get: |c| c.ui_theme.clone(), set: |c, v| c.ui_theme = v.to_string(), fonts: false } },
        Row { tab: 0, title: "Matugen Colour Mode", subtitle: "Light or dark palette generated from the wallpaper. Auto is light by day and dark at night, on the Night Light schedule (its times, or sunset and sunrise), even while Night Light itself is off.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Dark", "dark"), ("Light", "light"), ("Smart", "smart"), ("Auto (day and night)", "auto")]), get: |c| c.matugen_mode.clone(), set: |c, v| c.matugen_mode = v.to_string(), fonts: false } },
        Row { tab: 0, title: "Palette Scheme", subtitle: "Material You scheme used by matugen.", visible: always,
            control: Combo {
                options: |_| crate::settings::opts(&[("Smart", "scheme-smart"), ("Tonal Spot", "scheme-tonal-spot"), ("Expressive", "scheme-expressive"),
                    ("Fruit Salad", "scheme-fruit-salad"), ("Vibrant", "scheme-vibrant"), ("Rainbow", "scheme-rainbow"),
                    ("Neutral", "scheme-neutral"), ("Fidelity", "scheme-fidelity"), ("Content", "scheme-content"), ("Monochrome", "scheme-monochrome")]),
                get: |c| c.matugen_scheme.clone(), set: |c, v| c.matugen_scheme = v.to_string(), fonts: false } },
        heading(0, "Font & Size"),
        Row { tab: 0, title: "Font", subtitle: "Font for the shell and desktop widgets.", visible: always,
            control: Combo {
                options: |_| {
                    let mut v = vec![("System Default".to_string(), String::new())];
                    v.extend(uikit::font_families().into_iter().map(|f| (f.clone(), f)));
                    v
                },
                get: |c| if c.global_font == "System Default" { String::new() } else { c.global_font.clone() },
                set: |c, v| c.global_font = v.to_string(),
                fonts: true,
            } },
        Row { tab: 0, title: "Interface Scale", subtitle: "Size of cards and popups. Auto follows the screen resolution (100% at 1440p).", visible: always,
            control: Combo {
                options: |_| crate::settings::opts(&[("Auto", "0"), ("75%", "0.75"), ("90%", "0.9"), ("100%", "1"), ("110%", "1.1"), ("125%", "1.25"), ("150%", "1.5"), ("175%", "1.75"), ("200%", "2")]),
                get: |c| if c.ui_scale > 0.0 { format!("{}", c.ui_scale) } else { "0".into() },
                set: |c, v| c.ui_scale = v.parse().unwrap_or(0.0),
                fonts: false,
            } },
        heading(0, "Windows"),
        Row { tab: 0, title: "Window Background Blur", subtitle: "Compositor blur behind Lobster Drift cards.", visible: always,
            control: Switch(|c| c.blur_enabled, |c, v| c.blur_enabled = v) },
        Row { tab: 0, title: "Blur Strength", subtitle: "Blur passes and offset used by the compositor (level 1 to 5).",
            visible: |c| c.blur_enabled && lobster_common::blur::compositor().is_some(),
            control: Slider { min: 1.0, max: 5.0, step: 1.0, get: |c| lobster_common::blur::level(c.blur_strength) as f64, set: |c, v| c.blur_strength = v.round() as f32, fmt: |v| format!("Level {:.0}", v) } },
        Row { tab: 0, title: "Blur Widgets", subtitle: "Compositor blur behind the desktop widgets' cards. Each widget has its own switch under Widgets.", visible: |c| c.blur_enabled,
            control: Switch(|c| c.widget_blur, |c, v| c.widget_blur = v) },
        Row { tab: 0, title: "Window Shadows", subtitle: "Soft drop shadow under cards.", visible: always,
            control: Switch(|c| c.shadows_enabled, |c, v| c.shadows_enabled = v) },
        Row { tab: 0, title: "Window Background Opacity", subtitle: "Opacity of every card's background.", visible: always,
            control: Slider { min: 0.2, max: 1.0, step: 0.01, get: |c| c.background_opacity as f64, set: |c, v| c.background_opacity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Window Corner Radius", subtitle: "Corner rounding of every card.", visible: always,
            control: Slider { min: 0.0, max: 36.0, step: 1.0, get: |c| c.window_radius as f64, set: |c, v| c.window_radius = v as u32, fmt: |v| format!("{:.0} px", v) } },
        heading(0, "Shell Effects"),
        Row { tab: 0, title: "Spring Bounce", subtitle: "Overshoot and damping for shell popups, notifications and launcher entries.", visible: always,
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.shell_effects.spring_bounce as f64, set: |c, v| c.shell_effects.spring_bounce = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Glass Intensity", subtitle: "Alpha glass and sheen for shell surfaces, with a solid fallback when blur is unavailable.", visible: always,
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.shell_effects.glass_intensity as f64, set: |c, v| c.shell_effects.glass_intensity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Surface Dither", subtitle: "Subtle static noise on shell surfaces to reduce dark gradient banding.", visible: always,
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.shell_effects.dither_intensity as f64, set: |c, v| c.shell_effects.dither_intensity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Shell Accent", subtitle: "Accent for shell controls; Auto follows the active colour theme.", visible: always,
            control: Combo {
                options: |_| crate::settings::opts(&[("Auto", "auto"), ("Lobster", "#e6a8ff"), ("Mint", "#78e6ae"), ("Sky", "#8ab4f8"), ("Coral", "#ffb4ab")]),
                get: |c| c.shell_effects.accent.clone(),
                set: |c, v| c.shell_effects.accent = v.to_string(),
                fonts: false,
            } },
        Row { tab: 0, title: "Window Effects", subtitle: "", visible: |_| window_section(), control: Heading },
        Row { tab: 0, title: "", subtitle: "Checking compositor window effects…", visible: |_| window_checking(), control: Note },
        Row { tab: 0, title: "", subtitle: "Compositor window effects are unavailable; shell effects remain active.", visible: |_| window_unavailable(), control: Note },
        Row { tab: 0, title: "", subtitle: "This compositor does not expose window effects.", visible: |_| window_empty(), control: Note },
        Row { tab: 0, title: "Window Shader", subtitle: "Compositor shader and window visual effect, chosen like a theme.", visible: |_| window_shaders(),
            control: Combo {
                options: |_| crate::settings::opts(&[("None", "none"), ("Wobbly", "wobbly"), ("Bubble", "bubble"), ("Crisp SDR", "crisp_sdr")]),
                get: |c| c.driftwm_effects.shader.mode.clone(),
                set: |c, v| c.driftwm_effects.shader.mode = v.to_string(),
                fonts: false,
            } },
        Row { tab: 0, title: "Shader Intensity", subtitle: "Strength of the selected compositor shader.", visible: |c| window_shaders() && c.driftwm_effects.shader.mode != "none",
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.driftwm_effects.shader.intensity as f64, set: |c, v| c.driftwm_effects.shader.intensity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Window Physics", subtitle: "Spring motion and elastic collisions between compositor windows.", visible: |_| window_physics(),
            control: Switch(|c| c.driftwm_effects.physics.enabled, |c, v| c.driftwm_effects.physics.enabled = v) },
        Row { tab: 0, title: "Bounciness", subtitle: "Elastic collision and output-bound bounce strength.", visible: |c| window_physics() && c.driftwm_effects.physics.enabled,
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.driftwm_effects.physics.restitution as f64, set: |c, v| c.driftwm_effects.physics.restitution = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 0, title: "Physics Damping", subtitle: "How quickly window motion slows down.", visible: |c| window_physics() && c.driftwm_effects.physics.enabled,
            control: Slider { min: 0.0, max: 20.0, step: 0.5, get: |c| c.driftwm_effects.physics.damping as f64, set: |c, v| c.driftwm_effects.physics.damping = v as f32, fmt: |v| format!("{:.1}", v) } },
        Row { tab: 0, title: "Window Gap", subtitle: "Minimum gap used by compositor window collisions.", visible: |c| window_physics() && c.driftwm_effects.physics.enabled,
            control: Slider { min: 0.0, max: 64.0, step: 1.0, get: |c| c.driftwm_effects.physics.gap as f64, set: |c, v| c.driftwm_effects.physics.gap = v as f32, fmt: |v| format!("{:.0} px", v) } },
        Row { tab: 0, title: "Window Color", subtitle: "", visible: |_| window_color(), control: Heading },
        Row { tab: 0, title: "Color Space", subtitle: "sRGB for typical panels, or DCI-P3 for a P3-capable output.", visible: |_| window_color(),
            control: Combo {
                options: |_| crate::settings::opts(&[("sRGB", "srgb"), ("DCI-P3", "dci_p3")]),
                get: |c| c.driftwm_effects.color.color_space.clone(),
                set: |c, v| c.driftwm_effects.color.color_space = v.to_string(),
                fonts: false,
            } },
        Row { tab: 0, title: "Saturation", subtitle: "Compositor SDR output saturation.", visible: |_| window_color(),
            control: Slider { min: 0.0, max: 2.0, step: 0.01, get: |c| c.driftwm_effects.color.saturation as f64, set: |c, v| c.driftwm_effects.color.saturation = v as f32, fmt: |v| format!("{:.2}x", v) } },
        Row { tab: 0, title: "Contrast", subtitle: "Compositor SDR output contrast.", visible: |_| window_color(),
            control: Slider { min: 0.0, max: 2.0, step: 0.01, get: |c| c.driftwm_effects.color.contrast as f64, set: |c, v| c.driftwm_effects.color.contrast = v as f32, fmt: |v| format!("{:.2}x", v) } },
        Row { tab: 0, title: "Gamma", subtitle: "Compositor SDR output gamma.", visible: |_| window_color(),
            control: Slider { min: 0.1, max: 5.0, step: 0.05, get: |c| c.driftwm_effects.color.gamma as f64, set: |c, v| c.driftwm_effects.color.gamma = v as f32, fmt: |v| format!("{:.2}", v) } },
        Row { tab: 0, title: "SDR White", subtitle: "SDR white level for the compositor output pipeline.", visible: |_| window_color(),
            control: Slider { min: 0.1, max: 10.0, step: 0.1, get: |c| c.driftwm_effects.color.sdr_white as f64, set: |c, v| c.driftwm_effects.color.sdr_white = v as f32, fmt: |v| format!("{:.1}", v) } },
        Row { tab: 0, title: "Color Dithering", subtitle: "Compositor dithering to reduce dark gradient banding.", visible: |_| window_color(),
            control: Switch(|c| c.driftwm_effects.color.dither, |c, v| c.driftwm_effects.color.dither = v) },
        heading(0, "Motion"),
        Row { tab: 0, title: "Animations", subtitle: "Card open/close and in-card motion, synced to the display refresh.", visible: always,
            control: Switch(|c| c.animations_enabled, |c, v| c.animations_enabled = v) },
        Row { tab: 0, title: "Animation Speed", subtitle: "Multiplier for every animation (1.0 = original timings).", visible: |c| c.animations_enabled,
            control: Slider { min: 0.5, max: 2.0, step: 0.05, get: |c| c.animation_speed as f64, set: |c, v| c.animation_speed = v as f32, fmt: |v| format!("{:.2}x", v) } },
        heading(0, "Background Dim"),
        Row { tab: 0, title: "Dim Background", subtitle: "Darken the screen behind open cards.", visible: always,
            control: Switch(|c| c.dim_enabled, |c, v| c.dim_enabled = v) },
        Row { tab: 0, title: "Dim Strength", subtitle: "", visible: |c| c.dim_enabled,
            control: Slider { min: 0.0, max: 0.8, step: 0.01, get: |c| c.dim_opacity as f64, set: |c, v| c.dim_opacity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
    ]
}

fn rows_tab1() -> Vec<Row> {
    use Control::*;
    vec![
        heading(1, "General"),
        preview(1, Kind::Wallpaper, always),
        Row { tab: 1, title: "Wallpaper Directory", subtitle: "The directory containing your wallpaper images (~ is expanded).", visible: always,
            control: Text { get: |c| c.wallpaper_dir.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.wallpaper_dir = v.to_string(); true }, placeholder: "~/Pictures/Wallpapers", browse: true } },
        Row { tab: 1, title: WALLPAPER_DAEMON_ROW, subtitle: "The backend used to set and render your desktop wallpapers.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Built-in", "lobster"), ("Built-in Video", "lobster-video"), ("awww", "awww"), ("swww", "swww")]), get: |c| c.wallpaper_daemon.clone(), set: |c, v| c.wallpaper_daemon = v.to_string(), fonts: false } },
        Row { tab: 1, title: VIDEO_WALLPAPER_ROW, subtitle: "The video playing as your wallpaper. Wallpaper filters do not apply to it.", visible: |c| c.wallpaper_daemon == "lobster-video",
            control: Buttons(&[("Choose Video\u{2026}", Action::ChooseVideoWallpaper, ButtonKind::Primary)]) },
        Row { tab: 1, title: "Smooth Video", subtitle: "Plays the video at up to 60 frames a second with sharper (lanczos) scaling.", visible: |c| c.wallpaper_daemon == "lobster-video",
            control: Switch(|c| c.wallpaper_video_smooth, |c, v| c.wallpaper_video_smooth = v) },
        Row { tab: 1, title: "", subtitle: "Smooth video takes noticeably more CPU, often about twice as much.", control: Control::Note, visible: |c| c.wallpaper_daemon == "lobster-video" },
        Row { tab: 1, title: "Pause Video", subtitle: "Hold the video on its current frame while windows cover the desktop.", visible: |c| c.wallpaper_daemon == "lobster-video",
            control: Combo { options: |_| crate::settings::opts(&[("Never", "never"), ("When Windows Are Open", "windows"), ("When Windows Cover the Desktop", "covered"), ("When a Fullscreen App Has Focus", "fullscreen")]), get: |c| c.wallpaper_video_pause.clone(), set: |c, v| c.wallpaper_video_pause = v.to_string(), fonts: false } },
        Row { tab: 1, title: "Transition", subtitle: "How a new wallpaper replaces the old one.", visible: |c| c.wallpaper_daemon == "lobster",
            control: Combo { options: |_| crate::settings::opts(&[("Random", "random"), ("Fade", "fade"), ("Wipe", "wipe"), ("Grow", "grow"), ("None", "none")]), get: |c| c.wallpaper_transition.clone(), set: |c, v| c.wallpaper_transition = v.to_string(), fonts: false } },
        Row { tab: 1, title: "Use Wallpaper Filters", subtitle: "Choose a colour filter when applying a wallpaper.", visible: |c| c.wallpaper_daemon != "lobster-video",
            control: Switch(|c| c.wallpaper_filters_enabled, |c, v| c.wallpaper_filters_enabled = v) },
        heading(1, "Depth Effect"),
        Row { tab: 1, title: "Wallpaper Depth", subtitle: "Makes desktop widgets pass behind wallpaper foregrounds.", visible: always,
            control: Switch(|c| c.depth_enabled, |c, v| c.depth_enabled = v) },
        Row { tab: 1, title: DEPTH_STATUS_ROW, subtitle: "Status: checking\u{2026}", visible: |c| c.depth_enabled,
            control: Buttons(&[("Install CPU (~120 MB)", Action::DepthInstallCpu, ButtonKind::Primary), ("Install GPU support (~1.5 GB)", Action::DepthInstallGpu, ButtonKind::Primary)]) },
        Row { tab: 1, title: "Compute Device", subtitle: "Execution provider for neural depth estimation.", visible: |c| c.depth_enabled,
            control: Combo { options: |_| crate::settings::opts(&[("CPU", "cpu"), ("GPU (CUDA)", "cuda")]), get: |c| c.depth_device.clone(), set: |c, v| c.depth_device = v.to_string(), fonts: false } },
        Row { tab: 1, title: "Generate Automatically", subtitle: "Generate the mask when the wallpaper or parameters change.", visible: |c| c.depth_enabled,
            control: Switch(|c| c.depth_auto_generate, |c, v| c.depth_auto_generate = v) },
        Row { tab: 1, title: "Pre-Generate Masks", subtitle: "Generate masks for every wallpaper in the background.", visible: |c| c.depth_enabled,
            control: Switch(|c| c.depth_pregenerate, |c, v| c.depth_pregenerate = v) },
        heading(1, "Depth Mask"),
        Row { tab: 1, title: "Foreground Threshold", subtitle: "Lower threshold = more of the scene in front of widgets.", visible: |c| c.depth_enabled,
            control: Slider { min: 0.0, max: 100.0, step: 1.0, get: |c| c.depth_threshold as f64, set: |c, v| c.depth_threshold = v as u32, fmt: |v| format!("{:.0}%", v) } },
        Row { tab: 1, title: "Edge Feather", subtitle: "Smoothness between foreground and background (0-50).", visible: |c| c.depth_enabled,
            control: Slider { min: 0.0, max: 50.0, step: 1.0, get: |c| c.depth_feather as f64, set: |c, v| c.depth_feather = v as u32, fmt: |v| format!("{:.0}", v) } },
        Row { tab: 1, title: "Depth Actions", subtitle: "Generate the mask for the current wallpaper or clear cached files.", visible: |c| c.depth_enabled,
            control: Buttons(&[("Generate now", Action::DepthGenerate, ButtonKind::Primary), ("Clear cache", Action::DepthClear, ButtonKind::Danger)]) },
    ]
}

fn rows_tab2() -> Vec<Row> {
    use Control::*;
    vec![
        heading(2, "Layout"),
        Row { tab: 2, title: "Desktop Edit Mode", subtitle: "Reposition, resize, remove and re-add desktop widgets.", visible: always,
            control: Buttons(&[("Enter desktop edit mode", Action::EditMode, ButtonKind::Primary), ("Reset layout", Action::ResetLayout, ButtonKind::Danger)]) },
        heading(2, "Hot Corners"),
        Row { tab: 2, title: "Top Left Corner", subtitle: "Push the pointer into this corner of the screen to run an action. Fullscreen windows cover the corners.", visible: always,
            control: Combo { options: |_| corner_actions(), get: |c| c.hot_corners.top_left.clone(), set: |c, v| c.hot_corners.top_left = v.to_string(), fonts: false } },
        Row { tab: 2, title: "Top Right Corner", subtitle: "", visible: always,
            control: Combo { options: |_| corner_actions(), get: |c| c.hot_corners.top_right.clone(), set: |c, v| c.hot_corners.top_right = v.to_string(), fonts: false } },
        Row { tab: 2, title: "Bottom Left Corner", subtitle: "", visible: always,
            control: Combo { options: |_| corner_actions(), get: |c| c.hot_corners.bottom_left.clone(), set: |c, v| c.hot_corners.bottom_left = v.to_string(), fonts: false } },
        Row { tab: 2, title: "Bottom Right Corner", subtitle: "", visible: always,
            control: Combo { options: |_| corner_actions(), get: |c| c.hot_corners.bottom_right.clone(), set: |c, v| c.hot_corners.bottom_right = v.to_string(), fonts: false } },
        Row { tab: 2, title: "Corner Delay", subtitle: "How long the pointer rests in a corner before its action runs.", visible: |c| c.hot_corners.actions().iter().any(|a| *a != "none"),
            control: Combo { options: |_| crate::settings::opts(&[("Instant", "0"), ("Short", "150"), ("Medium", "300"), ("Long", "600")]), get: |c| c.hot_corners.delay_ms.to_string(), set: |c, v| c.hot_corners.delay_ms = v.parse().unwrap_or(150), fonts: false } },
    ]
}

fn rows_tab3() -> Vec<Row> {
    use Control::*;
    vec![
        Row { tab: WIDGETS_TAB, title: "Widget", subtitle: "Choose a widget to see its styles and options.", visible: |_| !widget_searching(),
            control: Combo { options: |_| WIDGET_ORDER.iter().enumerate().map(|(k, id)| (id.label().to_string(), k.to_string())).collect(), get: |_| WIDGET_SEL.load(Relaxed).to_string(), set: |_, v| WIDGET_SEL.store(v.parse().unwrap_or(0), Relaxed), fonts: false } },
        Row { tab: WIDGETS_TAB, title: "Style", subtitle: "", visible: |_| !widget_searching() && styles::has_styles(selected_widget()),
            control: WidgetStyles },
        Row { tab: WIDGETS_TAB, title: "Media Player", subtitle: "Album art, track info and controls.", visible: |_| widget_shown(WidgetId::Mpris),
            control: Switch(|c| c.desktop_layout.mpris.visible, |c, v| c.desktop_layout.mpris.visible = v) },
        Row { tab: WIDGETS_TAB, title: "System Tray", subtitle: "Status icons of running applications.", visible: |_| widget_shown(WidgetId::Tray),
            control: Switch(|c| c.desktop_layout.tray.visible, |c, v| c.desktop_layout.tray.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Digital Clock", subtitle: "Time and date.", visible: |_| widget_shown(WidgetId::Clock),
            control: Switch(|c| c.desktop_layout.clock.visible, |c, v| c.desktop_layout.clock.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Calendar", subtitle: "Month view with today highlighted.", visible: |_| widget_shown(WidgetId::Calendar),
            control: Switch(|c| c.desktop_layout.calendar.visible, |c, v| c.desktop_layout.calendar.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Analog Clock", subtitle: "Scalloped clock face with a ticking second dot.", visible: |_| widget_shown(WidgetId::AnalogClock),
            control: Switch(|c| c.desktop_layout.analogclock.visible, |c, v| c.desktop_layout.analogclock.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Shortcuts", subtitle: "Buttons that open Lobster Drift's cards.", visible: |_| widget_shown(WidgetId::Shortcuts),
            control: Switch(|c| c.desktop_layout.shortcuts.visible, |c, v| c.desktop_layout.shortcuts.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Phone", subtitle: "Battery, status and media of the paired phone, with find my phone.", visible: |_| widget_shown(WidgetId::Phone),
            control: Switch(|c| c.desktop_layout.phone.visible, |c, v| c.desktop_layout.phone.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Batteries", subtitle: "Battery levels of connected headphones, speakers, controllers and other devices.", visible: |_| widget_shown(WidgetId::Batteries),
            control: Switch(|c| c.desktop_layout.batteries.visible, |c, v| c.desktop_layout.batteries.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Weather", subtitle: "Current weather and three days ahead (Open-Meteo, no account needed). Click it to refresh.", visible: |_| widget_shown(WidgetId::Weather),
            control: Switch(|c| c.desktop_layout.weather.visible, |c, v| c.desktop_layout.weather.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Timer", subtitle: "The Control Centre's timer and stopwatch on the desktop, with their buttons.", visible: |_| widget_shown(WidgetId::Timer),
            control: Switch(|c| c.desktop_layout.timer.visible, |c, v| c.desktop_layout.timer.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Notes", subtitle: "Your pinned and latest notes on the desktop; click one to open it.", visible: |_| widget_shown(WidgetId::Notes),
            control: Switch(|c| c.desktop_layout.notes.visible, |c, v| c.desktop_layout.notes.visible = v) },
        Row { tab: WIDGETS_TAB, title: "Cat", subtitle: "A black cat that sleeps on your desktop. Hover over it to wake it up and watch it play.", visible: |_| widget_shown(WidgetId::Cat),
            control: Switch(|c| c.desktop_layout.cat.visible, |c, v| c.desktop_layout.set_cat_visible(v)) },
        Row { tab: WIDGETS_TAB, title: "Weather Place", subtitle: "A town or city. Empty: the blue light filter's location if set, else found from your IP address.", visible: |_| widget_shown(WidgetId::Weather),
            control: Text { get: |c| c.weather_location.clone(), set: |c, v| { c.weather_location = v.trim().to_string(); true }, placeholder: "e.g. Berlin", browse: false } },
        Row { tab: WIDGETS_TAB, title: "Lyrics", subtitle: "Karaoke and Ambient show the song's words in time with it, from a .lrc file beside the track or lyrics stored in the file.", visible: |c| widget_shown(WidgetId::Mpris) && matches!(c.desktop_layout.mpris.style.as_str(), "karaoke" | "ambient"),
            control: Switch(|c| c.lyrics_enabled, |c, v| c.lyrics_enabled = v) },
        Row { tab: WIDGETS_TAB, title: "Look Up Lyrics Online", subtitle: "Ask lrclib.net for lyrics the files do not have. This sends the title, artist, album and length of each song played; what it finds is kept in ~/.cache/lobster/lyrics.", visible: |c| widget_shown(WidgetId::Mpris) && c.lyrics_enabled && matches!(c.desktop_layout.mpris.style.as_str(), "karaoke" | "ambient"),
            control: Switch(|c| c.lyrics_online, |c, v| c.lyrics_online = v) },
        Row { tab: WIDGETS_TAB, title: "Animated Scene", subtitle: "Clouds drift, rain and snow fall and stars twinkle, about 12 times a second and only while the desktop is uncovered. Off: a still picture.", visible: |c| widget_shown(WidgetId::Weather) && c.desktop_layout.weather.style == "scene",
            control: Switch(|c| c.weather_scene_animated, |c, v| c.weather_scene_animated = v) },
        Row { tab: WIDGETS_TAB, title: "Fahrenheit", subtitle: "Show temperatures in \u{b0}F.", visible: |_| widget_shown(WidgetId::Weather),
            control: Switch(|c| c.weather_fahrenheit, |c, v| c.weather_fahrenheit = v) },
        Row { tab: WIDGETS_TAB, title: "Shortcut Buttons", subtitle: "Lit buttons are on the widget, in this order: click to add or remove one, drag to reorder. Removing one of your own deletes it. Phone shows only while phone sync is on.", visible: |_| !widget_searching() && selected_widget() == WidgetId::Shortcuts,
            control: Pills { options: shortcut_pills, get: shortcut_pills_get, set: shortcut_pills_set } },
        Row { tab: WIDGETS_TAB, title: "Add Application", subtitle: "A button that starts an installed application.", visible: |_| !widget_searching() && selected_widget() == WidgetId::Shortcuts,
            control: Combo { options: |_| app_choices(), get: |_| String::new(), set: add_app_shortcut, fonts: false } },
        Row { tab: WIDGETS_TAB, title: "Add Command", subtitle: "A button that runs a command: type a name, a colon and the command, then press Enter.", visible: |_| !widget_searching() && selected_widget() == WidgetId::Shortcuts,
            control: Text { get: |_| String::new(), set: |c, v| match crate::desktop::shortcuts::parse_command(v) {
                Some(cu) => { c.desktop_layout.shortcuts.shortcuts.add_custom(cu); true }
                None => v.trim().is_empty(),
            }, placeholder: "Files: nautilus", browse: false } },
        Row { tab: WIDGETS_TAB, title: "Hide Date", subtitle: "Show only the time.", visible: |c| !widget_searching() && selected_widget() == WidgetId::Clock && Face::from_style(&c.desktop_layout.clock.style).has_date(),
            control: Switch(|c| c.desktop_layout.clock.hide_date, |c, v| c.desktop_layout.clock.hide_date = v) },
        Row { tab: WIDGETS_TAB, title: "Widget Font", subtitle: "Default: the font chosen under Appearance.", visible: |c| !widget_searching() && widget_has_font(selected_widget(), c),
            control: Combo {
                options: |_| {
                    let mut v = vec![("Default".to_string(), String::new())];
                    v.extend(uikit::font_families().into_iter().map(|f| (f.clone(), f)));
                    v
                },
                get: |c| selected_widget().cfg(&c.desktop_layout).font_family.clone(),
                set: |c, v| selected_widget().cfg_mut(&mut c.desktop_layout).font_family = v.to_string(),
                fonts: true,
            } },
        Row { tab: WIDGETS_TAB, title: "Transparent Background", subtitle: "No card behind the widget.", visible: |_| !widget_searching(),
            control: Switch(|c| selected_widget().cfg(&c.desktop_layout).transparent_bg, |c, v| selected_widget().cfg_mut(&mut c.desktop_layout).transparent_bg = v) },
        Row { tab: WIDGETS_TAB, title: "Blur", subtitle: "Compositor blur behind the widget's card (Appearance > Blur Widgets turns it off for all).", visible: |c| !widget_searching() && c.blur_enabled && c.widget_blur && !selected_widget().cfg(&c.desktop_layout).transparent_bg,
            control: Switch(|c| selected_widget().cfg(&c.desktop_layout).blur, |c, v| selected_widget().cfg_mut(&mut c.desktop_layout).blur = v) },
        Row { tab: WIDGETS_TAB, title: "Behind Wallpaper Scenery", subtitle: "With Wallpaper Depth on, the wallpaper's foreground covers the widget.", visible: |c| !widget_searching() && c.depth_enabled,
            control: Switch(|c| selected_widget().cfg(&c.desktop_layout).send_to_background, |c, v| selected_widget().cfg_mut(&mut c.desktop_layout).send_to_background = v) },
    ]
}

fn rows_tab4() -> Vec<Row> {
    use Control::*;
    vec![
        heading(4, "Accounts and Feeds"),
        Row { tab: 4, title: "Calendars", subtitle: "iCalendar (.ics) links: Google Calendar's secret address in iCal format, a Nextcloud or iCloud share link, Outlook's ICS link, or a .ics file. Their addresses are kept in your keyring, not in Lobster Drift's settings; your password shows the list. Events show on the Calendar widget and in the notification centre.", visible: always,
            control: Calendars },
        Row { tab: 4, title: "Calendar Accounts", subtitle: "Google, Microsoft and CalDAV accounts (iCloud, Fastmail, Nextcloud) whose calendars sync both ways: add, change and delete events from the Calendar widget's day page. Kept by GNOME Online Accounts and evolution-data-server; there is also a local calendar on this computer.", visible: always,
            control: Buttons(&[("Accounts\u{2026}", Action::CalendarAccounts, ButtonKind::Primary), ("Calendars\u{2026}", Action::CalendarList, ButtonKind::Outline)]) },
        Row { tab: 4, title: "Event Reminders", subtitle: "A notification before each event with a start time.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Off", "0"), ("5 minutes before", "5"), ("10 minutes before", "10"), ("15 minutes before", "15"), ("30 minutes before", "30"), ("1 hour before", "60")]), get: |c| c.calendar_reminder_minutes.to_string(), set: |c, v| c.calendar_reminder_minutes = v.parse().unwrap_or(10), fonts: false } },
    ]
}

fn rows_tab5() -> Vec<Row> {
    use Control::*;
    vec![
        heading(5, "Bar"),
        Row { tab: 5, title: "Show Bar", subtitle: "A panel along one edge of the screen.", visible: always,
            control: Switch(|c| c.bar.enabled, |c, v| c.bar.enabled = v) },
        Row { tab: 5, title: "Style", subtitle: "", visible: |_| !widget_searching(), control: BarStyles },
        Row { tab: 5, title: "Layout", subtitle: "Edge to edge, one floating panel, or a separate island for each section.", visible: |c| bar_style_shown(c, "classic"),
            control: Combo { options: |_| crate::settings::opts(&[("Full Width", "full"), ("Floating", "floating"), ("Islands", "islands")]), get: |c| c.bar.layout_id().to_string(), set: |c, v| c.bar.set_layout(v), fonts: false } },
        Row { tab: 5, title: "Layout", subtitle: "A floating panel with rounded corners, or fixed edge to edge.", visible: |c| (widget_searching() || c.bar.style_id() != "classic") && c.bar.style_id() != "serpantinum",
            control: Combo { options: |_| crate::settings::opts(&[("Floating", "floating"), ("Fixed", "full")]), get: |c| if c.bar.edge_to_edge() { "full".into() } else { "floating".into() }, set: |c, v| c.bar.set_layout(v), fonts: false } },
        Row { tab: 5, title: "Workspace Style", subtitle: "How workspaces are drawn.", visible: |c| bar_style_shown(c, "classic"),
            control: Combo { options: |_| crate::settings::opts(&[("Numbers", "numbers"), ("Dots", "dots"), ("Pills", "pills")]), get: |c| c.bar.workspace_style.clone(), set: |c, v| c.bar.workspace_style = v.to_string(), fonts: false } },
        Row { tab: 5, title: "Rainbow Edge", subtitle: "A spectrum line along the bar's inner edge, brightest under the active workspace.", visible: |c| bar_style_shown(c, "lobster"),
            control: Switch(|c| c.bar.lobster_rainbow_edge, |c, v| c.bar.lobster_rainbow_edge = v) },
        Row { tab: 5, title: "Paper", subtitle: "Cream paper, or paper tinted with your colour scheme.", visible: |c| bar_style_shown(c, "halftone"),
            control: Combo { options: |_| crate::settings::opts(&[("Cream", "cream"), ("Palette Colour", "palette")]), get: |c| c.bar.halftone_paper.clone(), set: |c, v| c.bar.halftone_paper = v.to_string(), fonts: false } },
        Row { tab: 5, title: "Sound Effects", subtitle: "Comic words such as POW! and WHOOSH when something happens on the bar.", visible: |c| bar_style_shown(c, "halftone"),
            control: Switch(|c| c.bar.halftone_effects, |c, v| c.bar.halftone_effects = v) },
        Row { tab: 5, title: "Prompt Name", subtitle: "The name in the prompt at the start of the bar.", visible: |c| bar_style_shown(c, "terminal"),
            control: Text { get: |c| c.bar.terminal_prompt.clone(), set: |c, v| { c.bar.terminal_prompt = v.trim().to_string(); true }, placeholder: "lobster", browse: false } },
        Row { tab: 5, title: "Workspace Names", subtitle: "Names for the workspaces in order, separated by commas, such as web, code, chat. Empty: their numbers only. A side bar shows the numbers.", visible: |c| bar_style_shown(c, "terminal"),
            control: Text { get: |c| c.bar.terminal_names.clone(), set: |c, v| { c.bar.terminal_names = v.trim().to_string(); true }, placeholder: "web, code, chat", browse: false } },
        Row { tab: 5, title: "Text Colour", subtitle: "", visible: |c| bar_style_shown(c, "terminal"),
            control: Combo { options: |_| crate::settings::opts(&[("Green", "green"), ("Amber", "amber"), ("Palette Colour", "palette")]), get: |c| c.bar.terminal_color.clone(), set: |c, v| c.bar.terminal_color = v.to_string(), fonts: false } },
        Row { tab: 5, title: "Blinking Cursor", subtitle: "", visible: |c| bar_style_shown(c, "terminal"),
            control: Switch(|c| c.bar.terminal_cursor_blink, |c, v| c.bar.terminal_cursor_blink = v) },
        Row { tab: 5, title: "Shooting Stars", subtitle: "Now and then a shooting star crosses the bar.", visible: |c| bar_style_shown(c, "constellation"),
            control: Combo { options: |_| crate::settings::opts(&[("Off", "off"), ("Rare", "rare"), ("Often", "often")]), get: |c| c.bar.constellation_shooting_stars.clone(), set: |c, v| c.bar.constellation_shooting_stars = v.to_string(), fonts: false } },
        Row { tab: 5, title: "Moon Phase", subtitle: "Tonight's moon beside the clock.", visible: |c| bar_style_shown(c, "constellation"),
            control: Switch(|c| c.bar.constellation_moon, |c, v| c.bar.constellation_moon = v) },
        Row { tab: 5, title: "Position", subtitle: "The screen edge the bar sits on.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Top", "top"), ("Bottom", "bottom"), ("Left", "left"), ("Right", "right")]), get: |c| c.bar.position.clone(), set: |c, v| c.bar.position = v.to_string(), fonts: false } },
        Row { tab: 5, title: "Thickness", subtitle: "How tall the bar is, or how wide on a side edge.", visible: always,
            control: Slider { min: 28.0, max: 64.0, step: 1.0, get: |c| c.bar.thickness as f64, set: |c, v| c.bar.thickness = v.round() as u32, fmt: |v| format!("{v:.0} px") } },
        Row { tab: 5, title: "Screen Gap", subtitle: "Space between the bar and the screen edges.", visible: |c| !c.bar.edge_to_edge(),
            control: Slider { min: 0.0, max: 32.0, step: 1.0, get: |c| c.bar.gap as f64, set: |c, v| c.bar.gap = v.round() as u32, fmt: |v| format!("{v:.0} px") } },
        Row { tab: 5, title: "Corner Radius", subtitle: "Roundness of the bar's corners.", visible: |c| !c.bar.edge_to_edge(),
            control: Slider { min: 0.0, max: 32.0, step: 1.0, get: |c| c.bar.radius as f64, set: |c, v| c.bar.radius = v.round() as u32, fmt: |v| format!("{v:.0} px") } },
        Row { tab: 5, title: "Opacity", subtitle: "How solid the bar's background is.", visible: |c| c.bar.style_id() != "halftone",
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.bar.opacity as f64, set: |c, v| c.bar.opacity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        Row { tab: 5, title: "Auto-Hide", subtitle: "The bar slides away and comes back when the pointer reaches its screen edge. Windows use the whole screen.", visible: always,
            control: Switch(|c| c.bar.autohide, |c, v| c.bar.autohide = v) },
        Row { tab: 5, title: "Reserve Space", subtitle: "Windows stay clear of the bar instead of going under it.", visible: |c| !c.bar.autohide,
            control: Switch(|c| c.bar.reserve_space, |c, v| c.bar.reserve_space = v) },
        Row { tab: 5, title: "Hide Empty Workspaces", subtitle: "Only show workspaces with windows, and the active one.", visible: always,
            control: Switch(|c| c.bar.workspace_hide_empty, |c, v| c.bar.workspace_hide_empty = v) },
        heading(5, "On the Bar"),
        Row { tab: 5, title: "Volume and Brightness", subtitle: "Changes show on the bar in its style instead of the on-screen display, while the bar is on that screen.", visible: |c| c.bar.style_id() != "classic",
            control: Switch(|c| c.bar.show_osd, |c, v| c.bar.show_osd = v) },
        Row { tab: 5, title: "Notifications", subtitle: "Simple: notifications without buttons show on the bar; critical ones, ones with buttons or a picture preview (screenshots), and everything while a fullscreen window may cover the bar stay popups. All: popups only for critical ones and ones with buttons. A side bar shows a marker and the popup.", visible: |c| c.bar.style_id() != "classic",
            control: Combo { options: |_| crate::settings::opts(&[("Off", "off"), ("Simple Ones", "simple"), ("All", "all")]), get: |c| c.bar.notifications.clone(), set: |c, v| c.bar.notifications = v.to_string(), fonts: false } },
        heading(5, "Modules"),
        Row { tab: 5, title: "Arrangement", subtitle: "Drag modules between sections to arrange them. Click one to turn it on or off.", visible: always, control: BarModules },
        heading(5, "Clock"),
        Row { tab: 5, title: "Time Format", subtitle: "strftime format, such as %H:%M or %I:%M %p.", visible: always,
            control: Text { get: |c| c.bar.clock_format.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.bar.clock_format = v.to_string(); true }, placeholder: "%H:%M", browse: false } },
        Row { tab: 5, title: "Show Date", subtitle: "The date next to the time on a horizontal bar.", visible: always,
            control: Switch(|c| c.bar.clock_date, |c, v| c.bar.clock_date = v) },
        heading(5, "System Monitor"),
        Row { tab: 5, title: "CPU Usage", subtitle: "", visible: always, control: Switch(|c| c.bar.sysmon_cpu, |c, v| c.bar.sysmon_cpu = v) },
        Row { tab: 5, title: "Memory Usage", subtitle: "", visible: always, control: Switch(|c| c.bar.sysmon_memory, |c, v| c.bar.sysmon_memory = v) },
        Row { tab: 5, title: "CPU Temperature", subtitle: "", visible: always, control: Switch(|c| c.bar.sysmon_temperature, |c, v| c.bar.sysmon_temperature = v) },
        heading(5, "Media Player"),
        Row { tab: 5, title: "Show Title", subtitle: "The playing track next to the controls.", visible: always,
            control: Switch(|c| c.bar.media_title, |c, v| c.bar.media_title = v) },
    ]
}

fn rows_tab6() -> Vec<Row> {
    use Control::*;
    vec![
        heading(6, "Dock"),
        preview(6, Kind::Dock, always),
        Row { tab: 6, title: "Show Dock", subtitle: "Starts with your terminal, files and browser pinned. Right-click an app to pin or remove it.", visible: always,
            control: Switch(|c| c.dock.enabled, |c, v| c.dock.enabled = v) },
        Row { tab: 6, title: "Position", subtitle: "The screen edge the dock sits on.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Bottom", "bottom"), ("Left", "left"), ("Right", "right")]), get: |c| c.dock.position.clone(), set: |c, v| c.dock.position = v.to_string(), fonts: false } },
        Row { tab: 6, title: "Icon Size", subtitle: "", visible: always,
            control: Slider { min: 32.0, max: 72.0, step: 2.0, get: |c| c.dock.icon_size as f64, set: |c, v| c.dock.icon_size = v.round() as u32, fmt: |v| format!("{v:.0} px") } },
        Row { tab: 6, title: "Screen Gap", subtitle: "Space between the dock and the screen edge.", visible: always,
            control: Slider { min: 0.0, max: 32.0, step: 1.0, get: |c| c.dock.gap as f64, set: |c, v| c.dock.gap = v.round() as u32, fmt: |v| format!("{v:.0} px") } },
        Row { tab: 6, title: "Opacity", subtitle: "How solid the dock's background is.", visible: always,
            control: Slider { min: 0.0, max: 1.0, step: 0.05, get: |c| c.dock.opacity as f64, set: |c, v| c.dock.opacity = v as f32, fmt: |v| format!("{:.0}%", v * 100.0) } },
        heading(6, "Behaviour"),
        Row { tab: 6, title: "Auto-Hide", subtitle: "Smart keeps the dock up until windows are on screen. A hidden dock returns when you hover the screen edge.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Never", "off"), ("Always", "always"), ("Smart", "smart")]), get: |c| c.dock.autohide.clone(), set: |c, v| c.dock.autohide = v.to_string(), fonts: false } },
        Row { tab: 6, title: "Windows Behind Dock", subtitle: "Windows use the full screen and pass behind the dock.", visible: |c| c.dock.autohide == "off",
            control: Switch(|c| c.dock.windows_behind, |c, v| c.dock.windows_behind = v) },
    ]
}

fn rows_tab7() -> Vec<Row> {
    use Control::*;
    vec![
        preview(7, Kind::Launcher, always),
        Row { tab: 7, title: "Launcher Theme", subtitle: "The design of the app launcher.", visible: always,
            control: Combo { options: |_| crate::settings::opts(crate::launcher_themes::THEMES), get: |c| c.launcher_theme.clone(), set: |c, v| c.launcher_theme = v.to_string(), fonts: false } },
    ]
}

fn rows_tab8() -> Vec<Row> {
    use Control::*;
    vec![
        heading(8, "Sources"),
        Row { tab: 8, title: "Search Section Order", subtitle: "Order of the result sections in Spotlight.", visible: always,
            control: Combo {
                options: |_| {
                    let perms = ["apps,folders,files", "apps,files,folders", "folders,apps,files", "folders,files,apps", "files,apps,folders", "files,folders,apps"];
                    perms.iter().map(|p| (p.split(',').map(|s| { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(", "), p.to_string())).collect()
                },
                get: |c| c.search_section_order.clone(), set: |c, v| c.search_section_order = v.to_string(), fonts: false } },
        Row { tab: 8, title: "Quick Answers", subtitle: "Calculator (2*(3+4), 20% of 340), unit conversion (5 km in mi, 70 f to c) and \u{201c}> command\u{201d} in the launcher and search. Enter copies the result.", visible: always,
            control: Switch(|c| c.quick_answers, |c, v| c.quick_answers = v) },
        Row { tab: 8, title: "Web Search", subtitle: "Offered for anything typed in search (in the launcher only when no app matches); {} is the query. Empty turns it off.", visible: |c| c.quick_answers,
            control: Text { get: |c| c.web_search_url.clone(), set: |c, v| { c.web_search_url = v.trim().to_string(); true }, placeholder: "https://duckduckgo.com/?q={}", browse: false } },
        Row { tab: 8, title: "Search Applications", subtitle: "Include installed applications.", visible: always,
            control: Switch(|c| c.search_enable_apps, |c, v| c.search_enable_apps = v) },
        Row { tab: 8, title: "Search Folders", subtitle: "Include folders from the file index.", visible: always,
            control: Switch(|c| c.search_enable_folders, |c, v| c.search_enable_folders = v) },
        Row { tab: 8, title: "Search Files", subtitle: "Include files from the file index.", visible: always,
            control: Switch(|c| c.search_enable_files, |c, v| c.search_enable_files = v) },
        heading(8, "Results"),
        Row { tab: 8, title: "Max Folder Results", subtitle: "", visible: |c| c.search_enable_folders,
            control: Combo { options: |_| ["5", "10", "15", "20", "30"].iter().map(|s| (s.to_string(), s.to_string())).collect(),
                get: |c| c.search_max_folder_results.to_string(), set: |c, v| c.search_max_folder_results = v.parse().unwrap_or(10), fonts: false } },
        Row { tab: 8, title: "Max File Results", subtitle: "", visible: |c| c.search_enable_files,
            control: Combo { options: |_| ["10", "15", "20", "30", "50"].iter().map(|s| (s.to_string(), s.to_string())).collect(),
                get: |c| c.search_max_file_results.to_string(), set: |c, v| c.search_max_file_results = v.parse().unwrap_or(20), fonts: false } },
        Row { tab: 8, title: "Include Hidden Files & Folders", subtitle: "Show dot-files and dot-folders in results.", visible: always,
            control: Switch(|c| c.search_include_hidden, |c, v| c.search_include_hidden = v) },
        heading(8, "File Index"),
        Row { tab: 8, title: "Rebuild File Index", subtitle: "Indexes files system-wide for search (pkexec updatedb). Can take a few minutes.", visible: always,
            control: Buttons(&[("Rebuild index", Action::RebuildIndex, ButtonKind::Primary)]) },
    ]
}

fn rows_tab9() -> Vec<Row> {
    use Control::*;
    vec![
        heading(9, "Popups"),
        Row { tab: 9, title: "Popup Position", subtitle: "Where notification popups appear on screen.", visible: always,
            control: Combo {
                options: |_| crate::settings::opts(&[("Top Left", "top-left"), ("Top Center", "top-center"), ("Top Right", "top-right"),
                    ("Bottom Left", "bottom-left"), ("Bottom Center", "bottom-center"), ("Bottom Right", "bottom-right")]),
                get: |c| c.notification_popup_position.clone(),
                set: |c, v| c.notification_popup_position = v.to_string(),
                fonts: false,
            } },
        heading(9, "Sound"),
        Row { tab: 9, title: "Notification Sound", subtitle: "Play a sound when a notification arrives. Silent mode keeps it quiet, except for critical notifications.", visible: always,
            control: Switch(|c| c.notification_sound, |c, v| c.notification_sound = v) },
        Row { tab: 9, title: NOTIFICATION_SOUND_ROW, subtitle: "The sound notifications play. Choose Add New Sound to put your own in the list.", visible: |c| c.notification_sound,
            control: Combo { options: |_| sound_options(), get: |c| c.notification_sound_file.clone(), set: |c, v| c.notification_sound_file = v.to_string(), fonts: false } },
        Row { tab: 9, title: "Preview", subtitle: "Hear the sound that is selected.", visible: |c| c.notification_sound,
            control: Buttons(&[("Play Sound", Action::PlayNotificationSound, ButtonKind::Outline)]) },
        heading(9, "Notification Centre"),
        Row { tab: 9, title: "Notification Centre Position", subtitle: "Which side of the screen the notification center opens on.", visible: always,
            control: Combo {
                options: |_| crate::settings::opts(&[("Left", "left"), ("Center", "center"), ("Right", "right")]),
                get: |c| c.notification_center_position.clone(),
                set: |c, v| c.notification_center_position = v.to_string(),
                fonts: false,
            } },
        Row { tab: 9, title: "Control Centre Tiles", subtitle: "Tiles shown in the Control Centre; the others close up the gap. Drag a tile to change the order.", visible: always,
            control: Pills { options: |_| crate::settings::opts(&[("Network", "network"), ("Bluetooth", "bluetooth"), ("VPN", "vpn"), ("Notifications", "notifications"), ("Caffeine", "caffeine"), ("Game Mode", "game"), ("Timer", "timer"), ("Sound", "audio"), ("DriftWM", "effects")]), get: |c| c.nc_tiles.clone(), set: |c, v| c.nc_tiles = v } },
        Row { tab: 9, title: "Silent on a Schedule", subtitle: "Turn silent mode on and off at set times every day (critical notifications still pop up). Switching it by hand in between sticks until the next change.", visible: always,
            control: Switch(|c| c.silent_schedule_enabled, |c, v| c.silent_schedule_enabled = v) },
        Row { tab: 9, title: "Silent From", subtitle: "24-hour time, HH:MM.", visible: |c| c.silent_schedule_enabled,
            control: Text { get: |c| c.silent_schedule_start.clone(), set: |c, v| { if !valid_hhmm(v) { return false; } c.silent_schedule_start = v.trim().to_string(); true }, placeholder: "23:00", browse: false } },
        Row { tab: 9, title: "Silent Until", subtitle: "24-hour time, HH:MM; may be the next morning.", visible: |c| c.silent_schedule_enabled,
            control: Text { get: |c| c.silent_schedule_end.clone(), set: |c, v| { if !valid_hhmm(v) { return false; } c.silent_schedule_end = v.trim().to_string(); true }, placeholder: "07:00", browse: false } },
    ]
}

fn rows_tab10() -> Vec<Row> {
    use Control::*;
    vec![
        heading(10, "Design"),
        preview(10, Kind::Lock, always),
        Row { tab: 10, title: "Lock Screen Theme", subtitle: "The design of the lock screen.", visible: always,
            control: Combo { options: lock_theme_options, get: |c| shown_theme(c, &c.lockscreen_theme), set: |c, v| c.lockscreen_theme = v.to_string(), fonts: false } },
        Row { tab: 10, title: "Alignment", subtitle: "Align the lock screen elements to the left, center or right (Classic theme).", visible: |c| c.lockscreen_theme == "classic" || c.greeter_theme == "classic",
            control: Combo { options: |_| crate::settings::opts(&[("Left", "left"), ("Center", "center"), ("Right", "right")]), get: |c| c.lockscreen_alignment.clone(), set: |c, v| c.lockscreen_alignment = v.to_string(), fonts: false } },
        Row { tab: 10, title: "Power Menu", subtitle: "Allow Suspend, Reboot and Shutdown directly from the lock screen.", visible: always,
            control: Switch(|c| c.show_lockscreen_session_controls, |c, v| c.show_lockscreen_session_controls = v) },
        note(10, THEME_FILTER_NOTE),
        heading(10, "Idle & Lock"),
        Row { tab: 10, title: "Unlock Keyring Too", subtitle: "When the lock screen accepts your password, it also unlocks your keyring with it, so calendars and apps that keep passwords there need no second password. Works when the keyring's password is your login password. With Lobster Drift's keyring (Settings > System), the keyring is also locked while the screen is locked.", visible: always,
            control: Switch(|c| c.keyring_unlock_with_lock, |c, v| c.keyring_unlock_with_lock = v) },
        Row { tab: 10, title: "Lock When Idle", subtitle: "Lock the screen automatically when the system is idle.", visible: always,
            control: Switch(|c| c.manage_idle, |c, v| c.manage_idle = v) },
        Row { tab: 10, title: "Lock After (Minutes)", subtitle: "Minutes of inactivity before the screen locks.", visible: |c| c.manage_idle,
            control: Text { get: |c| c.idle_timeout.to_string(), set: |c, v| match v.trim().parse::<u32>() { Ok(n) if n >= 1 => { c.idle_timeout = n; true } _ => false }, placeholder: "5", browse: false } },
    ]
}

fn rows_tab11() -> Vec<Row> {
    use Control::*;
    vec![
        preview(11, Kind::Greeter, always),
        Row { tab: 11, title: "Unlock Keyring at Login", subtitle: "Logging in through the greeter also unlocks your keyring, so calendars and apps that keep passwords there need no second password. With Lobster Drift's keyring (Settings > System) Lobster Drift adds pam_lobster_keyring to /etc/pam.d/greetd. With gnome-keyring your keyring must be the \u{201c}login\u{201d} keyring with your login password: Lobster Drift renames your default keyring to it (after a backup in ~/.local/share) and adds pam_gnome_keyring to /etc/pam.d/greetd. Both ask for your password.", visible: always,
            control: Switch(|c| c.keyring_unlock_at_login, |c, v| c.keyring_unlock_at_login = v) },
        Row { tab: 11, title: "Greeter Theme", subtitle: "The design of the login screen.", visible: always,
            control: Combo { options: |c| { let mut o = crate::settings::opts(&[("Mirror the Lock Screen", "mirror")]); o.extend(lock_theme_options(c)); o }, get: |c| shown_theme(c, &c.greeter_theme), set: |c, v| c.greeter_theme = v.to_string(), fonts: false } },
        Row { tab: 11, title: "Remember Last User", subtitle: "Pre-select the last user and session on the next boot (applies after logout).", visible: always,
            control: Switch(|c| c.remember_last_user, |c, v| c.remember_last_user = v) },
        note(11, THEME_FILTER_NOTE),
    ]
}

fn rows_tab12() -> Vec<Row> {
    use Control::*;
    vec![
        heading(12, "Design"),
        Row { tab: 12, title: "Power Menu Theme", subtitle: "The design of the power menu.", visible: always,
            control: Combo { options: |_| crate::settings::opts(crate::power::THEMES), get: |c| crate::power::theme_id(&c.power_theme), set: |c, v| c.power_theme = v.to_string(), fonts: false } },
        preview(12, Kind::Power, always),
        Row { tab: 12, title: "Hold to Confirm", subtitle: "Logout, Reboot and Shutdown run only after being held for a second.", visible: always,
            control: Switch(|c| c.power_hold_to_confirm, |c, v| c.power_hold_to_confirm = v) },
        heading(12, "Actions"),
        Row { tab: 12, title: "Lock", subtitle: "Keep everything open behind the lock screen.", visible: always,
            control: Switch(|c| c.power_lock, |c, v| c.power_lock = v) },
        Row { tab: 12, title: "Logout", subtitle: "Close your apps and end this session.", visible: always,
            control: Switch(|c| c.power_logout, |c, v| c.power_logout = v) },
        Row { tab: 12, title: "Suspend", subtitle: "Pause in memory and wake up quickly.", visible: |_| lobster_common::power::support().suspend,
            control: Switch(|c| c.power_suspend, |c, v| c.power_suspend = v) },
        Row { tab: 12, title: "Sleep", subtitle: "Pause in memory with a safe copy on disk (hybrid sleep).", visible: |_| lobster_common::power::support().sleep,
            control: Switch(|c| c.power_sleep, |c, v| c.power_sleep = v) },
        Row { tab: 12, title: "Hibernate", subtitle: "Save everything to disk and power off.", visible: |_| lobster_common::power::support().hibernate,
            control: Switch(|c| c.power_hibernate, |c, v| c.power_hibernate = v) },
        Row { tab: 12, title: "Reboot", subtitle: "Close your apps and restart the computer.", visible: always,
            control: Switch(|c| c.power_reboot, |c, v| c.power_reboot = v) },
        Row { tab: 12, title: "Shutdown", subtitle: "Close your apps and power off.", visible: always,
            control: Switch(|c| c.power_shutdown, |c, v| c.power_shutdown = v) },
        Row { tab: 12, title: "", subtitle: "Sleep and Hibernate appear here when this computer supports them. Both need swap space on disk that is at least as large as your memory.", control: Control::Note,
            visible: |_| { let s = lobster_common::power::support(); !s.sleep || !s.hibernate } },
    ]
}

fn rows_tab13() -> Vec<Row> {
    use Control::*;
    vec![
        heading(13, "Monitor"),
        preview(13, Kind::Displays, |_| crate::displays::count() > 0),
        Row { tab: 13, title: "Monitor", subtitle: "Which monitor the settings below change.", visible: |_| crate::displays::count() > 1,
            control: Combo { options: |_| crate::displays::monitor_options(), get: |c| crate::displays::selected(c).map(|o| o.name).unwrap_or_default(), set: |c, v| c.display_output = v.to_string(), fonts: false } },
        Row { tab: 13, title: "Enabled", subtitle: "Turn this monitor off or on.", visible: |_| crate::displays::count() > 1,
            control: Switch(|c| crate::displays::entry(c).map(|e| e.enabled).unwrap_or(true), |c, v| crate::displays::update(c, |e| e.enabled = v)) },
        Row { tab: 13, title: "Resolution", subtitle: "Size and refresh rate. A change is undone after 15 seconds unless you keep it.", visible: |_| crate::displays::count() > 0,
            control: Combo { options: |_| crate::displays::mode_options(), get: |c| crate::displays::entry(c).map(|e| e.mode).unwrap_or_default(), set: |c, v| crate::displays::update(c, |e| e.mode = v.to_string()), fonts: false } },
        Row { tab: 13, title: "Display Scale", subtitle: "How large everything is drawn on this monitor (compositor scale).", visible: |_| crate::displays::count() > 0,
            control: Combo { options: |_| crate::displays::scale_options(), get: |c| crate::displays::entry(c).map(|e| format!("{:.2}", e.scale)).unwrap_or_default(), set: |c, v| { if let Ok(s) = v.parse::<f64>() { crate::displays::update(c, |e| e.scale = s) } }, fonts: false } },
        Row { tab: 13, title: "Rotation", subtitle: "", visible: |_| crate::displays::count() > 0,
            control: Combo { options: |_| crate::settings::opts(&[("Normal", "normal"), ("90\u{00B0}", "90"), ("180\u{00B0}", "180"), ("270\u{00B0}", "270"), ("Flipped", "flipped")]), get: |c| crate::displays::entry(c).map(|e| e.transform).unwrap_or_default(), set: |c, v| crate::displays::update(c, |e| e.transform = v.to_string()), fonts: false } },
        Row { tab: 13, title: "Adaptive Sync", subtitle: "Variable refresh rate (FreeSync / G-Sync Compatible).", visible: |c| crate::displays::selected(c).is_some_and(|o| o.adaptive_sync.is_some()),
            control: Switch(|c| crate::displays::entry(c).and_then(|e| e.adaptive_sync).unwrap_or(false), |c, v| crate::displays::update(c, |e| e.adaptive_sync = Some(v))) },
        Row { tab: 13, title: "Position", subtitle: "Top-left corner in the layout, as X,Y in logical pixels.", visible: |_| crate::displays::count() > 1,
            control: Text { get: |c| crate::displays::entry(c).and_then(|e| e.position).map(|(x, y)| format!("{x},{y}")).unwrap_or_default(), set: |c, v| match v.split_once(',').and_then(|(x, y)| Some((x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?))) { Some(p) => { crate::displays::update(c, |e| e.position = Some(p)); true } None => false }, placeholder: "0,0", browse: false } },
        heading(13, "Blue Light Filter"),
        Row { tab: 13, title: "Blue Light Filter", subtitle: "Adjust display colour temperature based on time or location.", visible: always,
            control: Switch(|c| c.blue_light_enabled, |c, v| c.blue_light_enabled = v) },
        Row { tab: 13, title: "Turn On Now", subtitle: "Force the blue light filter on.", visible: |c| c.blue_light_enabled,
            control: Switch(|c| c.blue_light_manual_on, |c, v| c.blue_light_manual_on = v) },
        Row { tab: 13, title: "Mode", subtitle: "How day and night are determined.", visible: |c| c.blue_light_enabled,
            control: Combo { options: |_| crate::settings::opts(&[("Fixed Time", "fixed_time"), ("Sunset/Sunrise", "sunset_sunrise")]),
                get: |c| if c.blue_light_mode == "time" { "fixed_time".into() } else { c.blue_light_mode.clone() }, set: |c, v| c.blue_light_mode = v.to_string(), fonts: false } },
        heading(13, "Schedule"),
        Row { tab: 13, title: "Night Starts (HH:MM)", subtitle: "Overnight windows like 22:00 to 06:00 are supported.", visible: |c| c.blue_light_enabled && c.blue_light_mode != "sunset_sunrise",
            control: Text { get: |c| c.blue_light_night_start.clone(), set: |c, v| { let v = v.trim(); if !valid_time(v) { return false; } c.blue_light_night_start = v.to_string(); true }, placeholder: "22:00", browse: false } },
        Row { tab: 13, title: "Night Ends (HH:MM)", subtitle: "", visible: |c| c.blue_light_enabled && c.blue_light_mode != "sunset_sunrise",
            control: Text { get: |c| c.blue_light_night_end.clone(), set: |c, v| { let v = v.trim(); if !valid_time(v) { return false; } c.blue_light_night_end = v.to_string(); true }, placeholder: "06:00", browse: false } },
        Row { tab: 13, title: "Use Location From IP", subtitle: "Look up coordinates automatically instead of entering them.", visible: |c| c.blue_light_enabled && c.blue_light_mode == "sunset_sunrise",
            control: Switch(|c| c.blue_light_use_ip_location, |c, v| c.blue_light_use_ip_location = v) },
        Row { tab: 13, title: "Latitude", subtitle: "Used to calculate sunrise and sunset.", visible: |c| c.blue_light_enabled && c.blue_light_mode == "sunset_sunrise" && !c.blue_light_use_ip_location,
            control: Text { get: |c| c.blue_light_latitude.clone(), set: |c, v| match v.trim().parse::<f64>() { Ok(x) if (-90.0..=90.0).contains(&x) => { c.blue_light_latitude = v.trim().to_string(); true } _ => v.trim().is_empty() && { c.blue_light_latitude.clear(); true } }, placeholder: "e.g. 12.97", browse: false } },
        Row { tab: 13, title: "Longitude", subtitle: "", visible: |c| c.blue_light_enabled && c.blue_light_mode == "sunset_sunrise" && !c.blue_light_use_ip_location,
            control: Text { get: |c| c.blue_light_longitude.clone(), set: |c, v| match v.trim().parse::<f64>() { Ok(x) if (-180.0..=180.0).contains(&x) => { c.blue_light_longitude = v.trim().to_string(); true } _ => v.trim().is_empty() && { c.blue_light_longitude.clear(); true } }, placeholder: "e.g. 77.59", browse: false } },
        heading(13, "Colour Temperature"),
        Row { tab: 13, title: "Transition Duration (Minutes)", subtitle: "The transition completes by the scheduled time.", visible: |c| c.blue_light_enabled,
            control: Text { get: |c| c.blue_light_transition_minutes.to_string(), set: |c, v| match v.trim().parse::<u32>() { Ok(n) if n <= 240 => { c.blue_light_transition_minutes = n; true } _ => false }, placeholder: "30", browse: false } },
        Row { tab: 13, title: "Day Temperature", subtitle: "Colour temperature during the day.", visible: |c| c.blue_light_enabled,
            control: Slider { min: 4500.0, max: 6500.0, step: 100.0, get: |c| c.blue_light_day_temp as f64, set: |c, v| c.blue_light_day_temp = v as u32, fmt: |v| format!("{:.0} K", v) } },
        Row { tab: 13, title: "Night Temperature", subtitle: "Colour temperature at night.", visible: |c| c.blue_light_enabled,
            control: Slider { min: 1500.0, max: 6500.0, step: 100.0, get: |c| c.blue_light_night_temp as f64, set: |c, v| c.blue_light_night_temp = v as u32, fmt: |v| format!("{:.0} K", v) } },
    ]
}

fn rows_tab14() -> Vec<Row> {
    use Control::*;
    vec![
        heading(14, "Network"),
        Row { tab: 14, title: "Network Tray Icon", subtitle: "Network status in the tray; its menu connects VPNs. Replaces nm-applet's icon.", visible: always,
            control: Switch(|c| c.network_tray, |c, v| c.network_tray = v) },
        Row { tab: 14, title: "Network Passwords", subtitle: "Ask for Wi-Fi, VPN and 802.1X secrets when NetworkManager needs them. Replaces nm-applet.", visible: always,
            control: Switch(|c| c.network_agent_enabled, |c, v| c.network_agent_enabled = v) },
        Row { tab: 14, title: "Save VPN User Names", subtitle: "Store the user name typed in the VPN prompt in the connection.", visible: |c| c.network_agent_enabled,
            control: Switch(|c| c.vpn_save_username, |c, v| c.vpn_save_username = v) },
        Row { tab: 14, title: "Save VPN Passwords", subtitle: "Store VPN passwords with NetworkManager (system-owned secrets, like nm-applet's \u{201C}store for all users\u{201D}).", visible: |c| c.network_agent_enabled,
            control: Switch(|c| c.vpn_save_password, |c, v| c.vpn_save_password = v) },
        heading(14, "Bluetooth"),
        Row { tab: 14, title: "Bluetooth Tray Icon", subtitle: "Bluetooth status in the tray; its menu connects devices and sends files. Replaces blueman's icon.", visible: always,
            control: Switch(|c| c.bluetooth_tray, |c, v| c.bluetooth_tray = v) },
        Row { tab: 14, title: "Receive Files", subtitle: "Accept files sent from phones and computers over Bluetooth (asks each time; needs bluez-obex). Replaces blueman's file receiving.", visible: always,
            control: Switch(|c| c.bluetooth_receive_files, |c, v| c.bluetooth_receive_files = v) },
        Row { tab: 14, title: "Bluetooth Download Folder", subtitle: "Where received files are saved (~ is expanded).", visible: |c| c.bluetooth_receive_files,
            control: Text { get: |c| c.bluetooth_download_dir.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.bluetooth_download_dir = v.to_string(); true }, placeholder: "~/Downloads", browse: true } },
    ]
}

fn rows_tab15() -> Vec<Row> {
    use Control::*;
    vec![
        heading(15, "Connection"),
        Row { tab: 15, title: "Phone Sync", subtitle: "Connect an Android phone running KDE Connect (same Wi-Fi). Needs the ports open: sudo ufw allow KDEConnect.", visible: always,
            control: Switch(|c| c.phone_enabled, |c, v| c.phone_enabled = v) },
        Row { tab: 15, title: "Device Name", subtitle: "How this computer appears on the phone. Empty = the host name.", visible: |c| c.phone_enabled,
            control: Text { get: |c| c.phone_device_name.clone(), set: |c, v| { c.phone_device_name = v.trim().chars().take(32).collect(); true }, placeholder: "host name", browse: false } },
        Row { tab: 15, title: "Pairing & Status", subtitle: "Pair a phone, see battery, media, notifications and transfers.", visible: |c| c.phone_enabled,
            control: Buttons(&[("Open the Phone card", Action::OpenPhone, ButtonKind::Primary)]) },
        heading(15, "Phone Card Access"),
        Row { tab: 15, title: "Shortcuts Button", subtitle: "A phone button in the desktop Shortcuts widget (when that widget is shown).", visible: |c| c.phone_enabled,
            control: Switch(|c| c.desktop_layout.shortcuts.shortcuts.phone, |c, v| c.desktop_layout.shortcuts.shortcuts.phone = v) },
        Row { tab: 15, title: "Tray Icon", subtitle: "A phone icon in the system tray (Lobster Drift's tray widget or any other tray).", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_tray, |c, v| c.phone_tray = v) },
        heading(15, "Remote Input"),
        Row { tab: 15, title: "Allow Remote Input", subtitle: "The phone can move the pointer and type (KDE Connect \u{201c}Remote input\u{201d} and presenter).", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_allow_input, |c, v| c.phone_allow_input = v) },
        Row { tab: 15, title: "Also While Locked", subtitle: "Accept remote input while the screen is locked.", visible: |c| c.phone_enabled && c.phone_allow_input,
            control: Switch(|c| c.phone_input_when_locked, |c, v| c.phone_input_when_locked = v) },
        heading(15, "Sync"),
        Row { tab: 15, title: "Clipboard", subtitle: "Copies go to the phone. From the phone, use Send clipboard in KDE Connect (Android blocks automatic reading).", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_clipboard_sync, |c, v| c.phone_clipboard_sync = v) },
        Row { tab: 15, title: "Media Control", subtitle: "The phone shows what plays here and controls it (KDE Connect \u{201c}Multimedia control\u{201d}).", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_media_control, |c, v| c.phone_media_control = v) },
        Row { tab: 15, title: "Phone Notifications", subtitle: "Show the phone's notifications here, with reply and actions. Allow notification access for KDE Connect on the phone.", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_notifications, |c, v| c.phone_notifications = v) },
        Row { tab: 15, title: "Notification Popups", subtitle: "Pop up phone notifications (they are always listed in the Phone card).", visible: |c| c.phone_enabled && c.phone_notifications,
            control: Switch(|c| c.phone_notification_popups, |c, v| c.phone_notification_popups = v) },
        heading(15, "Files"),
        Row { tab: 15, title: "Download Folder", subtitle: "Where files from the phone are saved (~ is expanded).", visible: |c| c.phone_enabled,
            control: Text { get: |c| c.phone_download_dir.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.phone_download_dir = v.to_string(); true }, placeholder: "~/Downloads", browse: true } },
        Row { tab: 15, title: "Open Received Files", subtitle: "Open each file with its default app when it arrives.", visible: |c| c.phone_enabled,
            control: Switch(|c| c.phone_open_received, |c, v| c.phone_open_received = v) },
    ]
}

fn rows_tab16() -> Vec<Row> {
    use Control::*;
    vec![
        heading(16, "Screenshots"),
        Row { tab: 16, title: "Screenshot Folder", subtitle: "Where screenshots are saved (~ is expanded).", visible: always,
            control: Text { get: |c| c.capture_screenshot_dir.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.capture_screenshot_dir = v.to_string(); true }, placeholder: "~/Pictures/Screenshots", browse: true } },
        Row { tab: 16, title: "Copy to Clipboard", subtitle: "Put every screenshot on the clipboard as an image.", visible: always,
            control: Switch(|c| c.capture_copy_to_clipboard, |c, v| c.capture_copy_to_clipboard = v) },
        Row { tab: 16, title: "Show the Pointer", subtitle: "Include the mouse pointer in screenshots and recordings.", visible: always,
            control: Switch(|c| c.capture_cursor, |c, v| c.capture_cursor = v) },
        heading(16, "Recording"),
        Row { tab: 16, title: "Recording Folder", subtitle: "Where recordings are saved (~ is expanded).", visible: always,
            control: Text { get: |c| c.capture_recording_dir.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.capture_recording_dir = v.to_string(); true }, placeholder: "~/Videos/Recordings", browse: true } },
        Row { tab: 16, title: "File Format", subtitle: "MKV and MP4 are both written as they record, so a crash still leaves a playable file.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("MKV", "mkv"), ("MP4", "mp4")]), get: |c| c.capture_container.clone(), set: |c, v| c.capture_container = v.to_string(), fonts: false } },
        Row { tab: 16, title: "Video Codec", subtitle: "Auto uses H.264 on the GPU (NVENC) when available, else x264.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Auto (H.264)", "auto"), ("HEVC", "hevc"), ("AV1", "av1")]), get: |c| c.capture_codec.clone(), set: |c, v| c.capture_codec = v.to_string(), fonts: false } },
        Row { tab: 16, title: "Quality", subtitle: "Higher quality means larger files.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Low", "low"), ("Medium", "medium"), ("High", "high"), ("Near lossless", "lossless")]), get: |c| c.capture_quality.clone(), set: |c, v| c.capture_quality = v.to_string(), fonts: false } },
        Row { tab: 16, title: "Copy Text Language", subtitle: "Languages for Copy text in the screenshot overlay (tesseract codes, e.g. eng or eng+deu; each needs its tesseract-data package).", visible: always,
            control: Text { get: |c| c.ocr_language.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.ocr_language = v.to_string(); true }, placeholder: "eng", browse: false } },
        Row { tab: 16, title: "Frame Rate", subtitle: "Most frames per second; still screens use none.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("30 fps", "30"), ("60 fps", "60")]), get: |c| c.capture_fps.to_string(), set: |c, v| c.capture_fps = v.parse().unwrap_or(60), fonts: false } },
        Row { tab: 16, title: "Desktop Audio", subtitle: "Record what the speakers play. Also switchable in the capture overlay.", visible: always,
            control: Switch(|c| c.capture_audio_desktop, |c, v| c.capture_audio_desktop = v) },
        Row { tab: 16, title: "Microphone", subtitle: "Record the default microphone. Also switchable in the capture overlay.", visible: always,
            control: Switch(|c| c.capture_audio_mic, |c, v| c.capture_audio_mic = v) },
        heading(16, "Replay Buffer"),
        Row { tab: 16, title: "Replay Buffer", subtitle: "Keeps the last seconds of the screen in memory (encoded on the GPU when it can) so you can save something that just happened: bind lobster-ctl screenshot replay to a key. Uses the recording folder, format, codec and quality above; desktop audio when that is on.", visible: always,
            control: Switch(|c| c.replay_enabled, |c, v| c.replay_enabled = v) },
        Row { tab: 16, title: "Replay Length", subtitle: "How much a saved replay holds.", visible: |c| c.replay_enabled,
            control: Combo { options: |_| crate::settings::opts(&[("15 seconds", "15"), ("30 seconds", "30"), ("1 minute", "60"), ("2 minutes", "120"), ("5 minutes", "300")]), get: |c| c.replay_seconds.to_string(), set: |c, v| c.replay_seconds = v.parse().unwrap_or(30), fonts: false } },
    ]
}

fn rows_tab17() -> Vec<Row> {
    use Control::*;
    vec![
        heading(17, "Lobster Drift Downloads"),
        Row { tab: 17, title: "Firefox Extension", subtitle: "Lobster Drift Downloads hands Firefox's downloads to Lobster Drift, adds Download with Lobster Drift to the link menu and finds videos on pages. Free on addons.mozilla.org.", visible: always,
            control: Buttons(&[("Get Lobster Drift Downloads", Action::FirefoxExtension, ButtonKind::Primary)]) },
        Row { tab: 17, title: "Download Folder", subtitle: "Where Lobster Drift's own downloads go (lobster-ctl download and the Lobster Drift Downloads Firefox extension). Empty: your Downloads folder.", visible: always,
            control: Text { get: |c| c.download_dir.clone(), set: |c, v| { c.download_dir = v.trim().to_string(); true }, placeholder: "~/Downloads", browse: true } },
        Row { tab: 17, title: "Confirm Browser Downloads", subtitle: "A download Firefox hands to Lobster Drift opens a card first: change its name or folder, then Download (or Cancel).", visible: always,
            control: Switch(|c| c.download_confirm, |c, v| c.download_confirm = v) },
        Row { tab: 17, title: "Connections per Download", subtitle: "A download starts on one connection and adds more while they help, up to this many. Servers that allow fewer get fewer.", visible: always,
            control: Slider { min: 1.0, max: 16.0, step: 1.0, get: |c| c.download_connections as f64, set: |c, v| c.download_connections = v.round() as u32, fmt: |v| format!("{v:.0}") } },
        Row { tab: 17, title: "Downloads at Once", subtitle: "More wait in the queue and start as others finish.", visible: always,
            control: Slider { min: 1.0, max: 8.0, step: 1.0, get: |c| c.download_max_active as f64, set: |c, v| c.download_max_active = v.round() as u32, fmt: |v| format!("{v:.0}") } },
        Row { tab: 17, title: "Speed Limit", subtitle: "Shared by all running downloads.", visible: always,
            control: Slider { min: 0.0, max: 100.0, step: 1.0, get: |c| (c.download_speed_limit_kb / 1024) as f64, set: |c, v| c.download_speed_limit_kb = v.round() as u32 * 1024, fmt: |v| if v < 0.5 { "No limit".into() } else { format!("{v:.0} MB/s") } } },
        heading(17, "Browser Downloads"),
        Row { tab: 17, title: "Download Progress", subtitle: "A pill at the top of the screen while browsers or brisk download into your Downloads folder, and a notification with Open and Show in Folder when a download finishes.", visible: always,
            control: Switch(|c| c.downloads_watch, |c, v| c.downloads_watch = v) },
        Row { tab: 17, title: "More Download Folders", subtitle: "Lobster Drift follows your Downloads folder and the folders Firefox, Chromium-based browsers and brisk save to. Add other folders here, separated by spaces.", visible: |c| c.downloads_watch,
            control: Text { get: |c| c.downloads_extra_dirs.join(" "), set: |c, v| { c.downloads_extra_dirs = v.split_whitespace().map(str::to_string).collect(); true }, placeholder: "~/Videos/Incoming", browse: false } },
    ]
}

fn rows_tab18() -> Vec<Row> {
    use Control::*;
    vec![
        Row { tab: 18, title: "Language", subtitle: "Language of the Settings window. Auto follows your system language.", visible: always,
            control: Combo { options: |_| crate::settings::opts(lobster_common::i18n::LANGUAGES), get: |c| c.language.clone(), set: |c, v| c.language = v.to_string(), fonts: false } },
        heading(18, "System"),
        Row { tab: 18, title: "Export Config", subtitle: "Save your settings to a file.", visible: always,
            control: Buttons(&[("Export\u{2026}", Action::ExportConfig, ButtonKind::Outline), ("Import\u{2026}", Action::ImportConfig, ButtonKind::Outline)]) },
        heading(18, "Authentication"),
        Row { tab: 18, title: "Polkit Agent", subtitle: "Ask for your password when an app needs administrator rights. Replaces polkit-gnome (stop it first: only one agent per session).", visible: always,
            control: Switch(|c| c.polkit_agent_enabled, |c, v| c.polkit_agent_enabled = v) },
        Row { tab: 18, title: "Use Lobster Drift's Keyring", subtitle: "Lobster Drift keeps your saved passwords (browsers, email, online accounts, Wi-Fi apps) in its own keyring instead of gnome-keyring: Argon2id and authenticated encryption, secrets locked in memory. Turning it on copies your passwords over and turns gnome-keyring off; with pam_lobster_keyring installed it also lets the greeter unlock it at login and keeps it on your login password when you change that (/etc/pam.d/greetd and passwd, one admin prompt). Turning it off brings gnome-keyring back and can copy them back. Never used while another keyring (KeePassXC, KWallet) provides the service.", visible: always,
            control: Switch(|c| c.lobster_keyring, |c, v| c.lobster_keyring = v) },
        Row { tab: 18, title: "Apps With Keyring Access", subtitle: "An app reads the passwords it saved itself; for any other it asks you first, once, and keeps your answer. See the answers and forget one.", visible: |c| c.lobster_keyring,
            control: Buttons(&[("Apps\u{2026}", Action::KeyringAccess, ButtonKind::Primary)]) },
        Row { tab: 18, title: "Keyring Prompts", subtitle: "Ask for the keyring password (gnome-keyring) in a Lobster Drift card. Replaces gcr-prompter; restart Lobster Drift after turning it off.", visible: always,
            control: Switch(|c| c.keyring_prompter_enabled, |c, v| c.keyring_prompter_enabled = v) },
        heading(18, "Updates"),
        Row { tab: 18, title: "New Lobster Drift Releases", subtitle: "Asks GitHub every 6 hours for Lobster Drift's latest release and notifies you once about each newer one. Clicking the notification opens the release page; updating is up to you.", visible: always,
            control: Switch(|c| c.release_notifications, |c, v| c.release_notifications = v) },
        Row { tab: 18, title: "Update Notifications", subtitle: "Checks for package updates when Lobster Drift starts (checkupdates, and yay or paru for the AUR). Without updates it keeps checking now and then; once it has told you, it waits until the updates are installed or Lobster Drift restarts. The bar's Updates module shows the count.", visible: always,
            control: Switch(|c| c.update_notifications, |c, v| c.update_notifications = v) },
        Row { tab: 18, title: "Updates Tray Icon", subtitle: "A tray icon while updates are available: Update Now and Check Again.", visible: always,
            control: Switch(|c| c.updates_tray, |c, v| c.updates_tray = v) },
        Row { tab: 18, title: "Check Every", subtitle: "Hours between checks while no updates are waiting.", visible: always,
            control: Combo { options: |_| crate::settings::opts(&[("Hour", "1"), ("3 hours", "3"), ("6 hours", "6"), ("12 hours", "12"), ("Day", "24")]), get: |c| c.bar.updates_interval_hours.to_string(), set: |c, v| c.bar.updates_interval_hours = v.parse().unwrap_or(3), fonts: false } },
        Row { tab: 18, title: "Update Command", subtitle: "Run in a terminal by Update (empty: yay, paru or sudo pacman -Syu).", visible: always,
            control: Text { get: |c| c.bar.updates_command.clone(), set: |c, v| { c.bar.updates_command = v.trim().to_string(); true }, placeholder: "yay", browse: false } },
        heading(18, "Window Switcher"),
        Row { tab: 18, title: "Window Switcher", subtitle: "Alt+Tab shows your windows with previews, most recent first; let go of Alt to switch. Turning it on checks whether your compositor already uses Alt+Tab.", visible: always,
            control: Switch(|c| c.window_switcher, |c, v| { c.window_switcher = v; switcher_check(v); }) },
        Row { tab: 18, title: SWITCHER_ROW, subtitle: "", visible: |c| c.window_switcher && !SWITCHER_STATUS.lock().unwrap().is_empty(),
            control: Note },
        heading(18, "Battery"),
        Row { tab: 18, title: "Low Battery Warnings", subtitle: "On a laptop: a notification at 20 %, 10 % and 5 % while running on battery.", visible: always,
            control: Switch(|c| c.battery_warnings, |c, v| c.battery_warnings = v) },
        Row { tab: 18, title: "Power Saver When Low", subtitle: "Switch to the power-saver profile at the first warning; the previous profile comes back when you plug in.", visible: |c| c.battery_warnings,
            control: Switch(|c| c.battery_auto_saver, |c, v| c.battery_auto_saver = v) },
        Row { tab: 18, title: "Charge Limit", subtitle: "Stop charging before the battery is full, so it wears out more slowly when the laptop stays plugged in. Changing it may ask for your password.", visible: |_| *CHARGE_LIMIT,
            control: Combo { options: |_| crate::settings::opts(&[("Off", "0"), ("60 %", "60"), ("70 %", "70"), ("80 %", "80"), ("90 %", "90")]), get: |c| c.battery_charge_limit.to_string(), set: |c, v| c.battery_charge_limit = v.parse().unwrap_or(0), fonts: false } },
        heading(18, "Setup Guide"),
        Row { tab: 18, title: "Setup Guide", subtitle: "The tour shown after installing: the main features with an option to turn each on.", visible: always,
            control: Buttons(&[("Open Setup Guide", Action::RunGuide, ButtonKind::Outline)]) },
        heading(18, "Compositor"),
        Row { tab: 18, title: "Shortcuts and Window Rules", subtitle: "Change your compositor's key bindings and window rules (MangoWM, niri or Hyprland). Lobster Drift edits the config files in place and keeps a .lobster-bak copy of each.", visible: always,
            control: Buttons(&[("Shortcuts\u{2026}", Action::EditShortcuts, ButtonKind::Outline), ("Window Rules\u{2026}", Action::EditRules, ButtonKind::Outline)]) },
        heading(18, "Backup"),
        Row { tab: 18, title: "Earlier Settings", subtitle: "Before the first change each time Settings is used, Lobster Drift keeps a copy of your settings (the last 20). Pick one to go back to it; Undo brings the present ones back.", visible: always,
            control: Combo { options: |_| history_options(), get: |_| String::new(), set: |c, v| {
                if let Some(old) = (!v.is_empty()).then(|| lobster_common::config_history::load(std::path::Path::new(v))).flatten() {
                    *c = old;
                }
            }, fonts: false } },
        heading(18, "Removable Drives"),
        Row { tab: 18, title: "Drive Notifications", subtitle: "Announce USB drives and SD cards as they are plugged in, with Open and Eject. Replaces udiskie.", visible: always,
            control: Switch(|c| c.drives_enabled, |c, v| c.drives_enabled = v) },
        Row { tab: 18, title: "Drives Tray Icon", subtitle: "A tray icon while a removable drive is plugged in: open or eject each one.", visible: always,
            control: Switch(|c| c.drives_tray, |c, v| c.drives_tray = v) },
        Row { tab: 18, title: "Mount Automatically", subtitle: "Mount a plugged-in drive right away (under /run/media).", visible: |c| c.drives_enabled,
            control: Switch(|c| c.drives_automount, |c, v| c.drives_automount = v) },
        heading(18, "Privacy"),
        Row { tab: 18, title: "Privacy Indicator", subtitle: "A pill in the top-right corner while an app uses the microphone or camera, or your screen is shared. Hover to see which apps; Stop ends screen sharing.", visible: always,
            control: Switch(|c| c.privacy_indicator, |c, v| c.privacy_indicator = v) },
        heading(18, "Desktop Portal"),
        Row { tab: 18, title: "Screenshots and Screen Sharing", subtitle: "Apps take screenshots, pick colours and share your screen through Lobster Drift (xdg-desktop-portal). Replaces xdg-desktop-portal-wlr; restart Lobster Drift after turning it off.", visible: always,
            control: Switch(|c| c.portal_enabled, |c, v| c.portal_enabled = v) },
        heading(18, "Music Player Daemon"),
        Row { tab: 18, title: "MPD Media Controls", subtitle: "Show MPD as a media player (MPRIS) for media keys, the media widget and the phone. Replaces mpd-mpris.", visible: always,
            control: Switch(|c| c.mpd_mpris_enabled, |c, v| c.mpd_mpris_enabled = v) },
        Row { tab: 18, title: "MPD Host", subtitle: "Host name, or the path of MPD's socket.", visible: |c| c.mpd_mpris_enabled,
            control: Text { get: |c| c.mpd_host.clone(), set: |c, v| { let v = v.trim(); if v.is_empty() { return false; } c.mpd_host = v.to_string(); true }, placeholder: "127.0.0.1", browse: false } },
        Row { tab: 18, title: "MPD Port", subtitle: "TCP port (not used with a socket path).", visible: |c| c.mpd_mpris_enabled && !c.mpd_host.starts_with('/'),
            control: Text { get: |c| c.mpd_port.to_string(), set: |c, v| match v.trim().parse::<u16>() { Ok(n) if n > 0 => { c.mpd_port = n; true } _ => false }, placeholder: "6600", browse: false } },
    ]
}
