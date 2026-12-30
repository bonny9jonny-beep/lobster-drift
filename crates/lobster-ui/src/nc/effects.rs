use super::*;

const CHOICE_GAP: f64 = 6.0;
const CHOICE_H: f64 = 32.0;
const SLIDER_H: f64 = 54.0;
const SWITCH_H: f64 = 44.0;

impl NcView {
    pub(super) fn draw_effects(&mut self, cr: *mut Cairo, r: Rect, p: &Pal) {
        if !lobster_common::driftwm::available() {
            self.empty_state(cr, r, "monitor", true, "Compositor window effects are unavailable", p);
            return;
        }
        if let Some(note) = lobster_common::compositor::window_effects_note() {
            self.empty_state(cr, r, "monitor", true, note, p);
            return;
        }
        self.scrolled(cr, TAB_EFFECTS, r, |v, y| v.effects_content(cr, r, y, p));
    }

    fn effects_content(&mut self, cr: *mut Cairo, r: Rect, mut y: f64, p: &Pal) -> f64 {
        let start = y;
        text_v(
            cr,
            r.x,
            y,
            28.0,
            "Window Effects",
            &font(16.0, "Bold"),
            p.fg,
            Some(r.w),
        );
        text_v(
            cr,
            r.x,
            y + 27.0,
            20.0,
            "Compositor shaders, physics and SDR color",
            &font(12.0, ""),
            alpha(p.fg, 0.65),
            Some(r.w),
        );
        y += 54.0;

        text_v(
            cr,
            r.x,
            y,
            22.0,
            "Window effect",
            &font(13.0, "Bold"),
            alpha(p.fg, 0.8),
            None,
        );
        y += 26.0;
        let mode = self.driftwm_effects.shader.mode.clone();
        let modes = ["none", "wobbly", "bubble", "crisp_sdr"];
        let selected = modes.iter().position(|m| *m == mode).unwrap_or(0);
        let choices = [
            ("None", Hit::DriftShader(0)),
            ("Wobbly", Hit::DriftShader(1)),
            ("Bubble", Hit::DriftShader(2)),
            ("Crisp SDR", Hit::DriftShader(3)),
        ];
        y += self.effect_choices(cr, r.x, y, r.w, &choices, selected, p);
        y += 8.0;
        if mode != "none" {
            y += self.effect_slider(
                cr,
                r.x,
                y,
                r.w,
                "Shader intensity",
                Hit::DriftIntensity,
                self.driftwm_effects.shader.intensity as f64,
                0.0,
                1.0,
                |v| format!("{:.0}%", v * 100.0),
                p,
            );
        }

        y += self.effect_switch(
            cr,
            r.x,
            y,
            r.w,
            "Window physics",
            Hit::DriftPhysics,
            self.driftwm_effects.physics.enabled,
            0,
            p,
        );
        if self.driftwm_effects.physics.enabled {
            y += self.effect_slider(
                cr,
                r.x,
                y,
                r.w,
                "Bounciness",
                Hit::DriftRestitution,
                self.driftwm_effects.physics.restitution as f64,
                0.0,
                1.0,
                |v| format!("{:.0}%", v * 100.0),
                p,
            );
            y += self.effect_slider(
                cr,
                r.x,
                y,
                r.w,
                "Physics damping",
                Hit::DriftDamping,
                self.driftwm_effects.physics.damping as f64,
                0.0,
                20.0,
                |v| format!("{v:.1}"),
                p,
            );
            y += self.effect_slider(
                cr,
                r.x,
                y,
                r.w,
                "Window gap",
                Hit::DriftGap,
                self.driftwm_effects.physics.gap as f64,
                0.0,
                64.0,
                |v| format!("{v:.0} px"),
                p,
            );
        }
        y += 8.0;

        text_v(
            cr,
            r.x,
            y,
            22.0,
            "SDR color",
            &font(13.0, "Bold"),
            alpha(p.fg, 0.8),
            None,
        );
        y += 26.0;
        let color_space = self.driftwm_effects.color.color_space.as_str();
        let color_choices = [
            ("sRGB", Hit::DriftColorSpace(0)),
            ("DCI-P3", Hit::DriftColorSpace(1)),
        ];
        y += self.effect_choices(
            cr,
            r.x,
            y,
            r.w,
            &color_choices,
            usize::from(color_space == "dci_p3"),
            p,
        );
        y += 8.0;
        y += self.effect_slider(
            cr,
            r.x,
            y,
            r.w,
            "Saturation",
            Hit::DriftSaturation,
            self.driftwm_effects.color.saturation as f64,
            0.0,
            2.0,
            |v| format!("{v:.2}x"),
            p,
        );
        y += self.effect_slider(
            cr,
            r.x,
            y,
            r.w,
            "Contrast",
            Hit::DriftContrast,
            self.driftwm_effects.color.contrast as f64,
            0.0,
            2.0,
            |v| format!("{v:.2}x"),
            p,
        );
        y += self.effect_slider(
            cr,
            r.x,
            y,
            r.w,
            "Gamma",
            Hit::DriftGamma,
            self.driftwm_effects.color.gamma as f64,
            0.1,
            5.0,
            |v| format!("{v:.2}"),
            p,
        );
        y += self.effect_slider(
            cr,
            r.x,
            y,
            r.w,
            "SDR white",
            Hit::DriftSdrWhite,
            self.driftwm_effects.color.sdr_white as f64,
            0.1,
            10.0,
            |v| format!("{v:.1}"),
            p,
        );
        y += self.effect_switch(
            cr,
            r.x,
            y,
            r.w,
            "Color dithering",
            Hit::DriftDither,
            self.driftwm_effects.color.dither,
            1,
            p,
        );
        y - start
    }

    fn effect_choices(
        &mut self,
        cr: *mut Cairo,
        x: f64,
        y: f64,
        w: f64,
        choices: &[(&str, Hit)],
        selected: usize,
        p: &Pal,
    ) -> f64 {
        let columns = if choices.len() > 2 {
            2
        } else {
            choices.len().max(1)
        };
        let rows = choices.len().div_ceil(columns);
        let cell_w = (w - CHOICE_GAP * (columns - 1) as f64) / columns as f64;
        for (i, (label, hit)) in choices.iter().enumerate() {
            let column = i % columns;
            let row = i / columns;
            let cell = Rect {
                x: x + column as f64 * (cell_w + CHOICE_GAP),
                y: y + row as f64 * (CHOICE_H + CHOICE_GAP),
                w: cell_w,
                h: CHOICE_H,
            };
            widgets::button(
                cr,
                cell,
                label,
                "",
                true,
                i == selected,
                true,
                hv!(self, *hit),
                p,
            );
            self.hits.push((*hit, cell));
        }
        rows as f64 * (CHOICE_H + CHOICE_GAP) - CHOICE_GAP
    }

    #[allow(clippy::too_many_arguments)]
    fn effect_slider(
        &mut self,
        cr: *mut Cairo,
        x: f64,
        y: f64,
        w: f64,
        label: &str,
        hit: Hit,
        value: f64,
        min: f64,
        max: f64,
        fmt: fn(f64) -> String,
        p: &Pal,
    ) -> f64 {
        text_v(cr, x, y, 20.0, label, &font(13.0, ""), p.fg, Some(w - 90.0));
        let value_text = fmt(value);
        let (value_w, _) = text_size(cr, &value_text, &font(12.0, ""));
        text_v(
            cr,
            x + w - value_w,
            y,
            20.0,
            &value_text,
            &font(12.0, ""),
            alpha(p.fg, 0.65),
            None,
        );
        let track = Rect {
            x,
            y: y + 24.0,
            w,
            h: 28.0,
        };
        let normalized = ((value - min) / (max - min)).clamp(0.0, 1.0);
        widgets::slider(cr, track, normalized, p);
        self.hits.push((hit, track));
        SLIDER_H
    }

    fn effect_switch(
        &mut self,
        cr: *mut Cairo,
        x: f64,
        y: f64,
        w: f64,
        label: &str,
        hit: Hit,
        enabled: bool,
        knob: usize,
        p: &Pal,
    ) -> f64 {
        text_v(
            cr,
            x,
            y,
            SWITCH_H,
            label,
            &font(13.0, ""),
            p.fg,
            Some(w - 58.0),
        );
        self.driftwm_knobs[knob].set_spring(
            if enabled { 1.0 } else { 0.0 },
            crate::ui::SPRING_KNOB,
            self.time_scale,
        );
        widgets::switch(
            cr,
            x + w - 42.0,
            y + 10.0,
            self.driftwm_knobs[knob].value(),
            true,
            p,
        );
        self.hits.push((
            hit,
            Rect {
                x,
                y,
                w,
                h: SWITCH_H,
            },
        ));
        SWITCH_H
    }

    pub(super) fn driftwm_activate(&mut self, hit: Hit) {
        if !lobster_common::compositor::window_effects_available() {
            return;
        }
        match hit {
            Hit::DriftShader(i) => {
                self.driftwm_effects.shader.mode = ["none", "wobbly", "bubble", "crisp_sdr"]
                    .get(i)
                    .unwrap_or(&"none")
                    .to_string();
            }
            Hit::DriftColorSpace(i) => {
                self.driftwm_effects.color.color_space =
                    if i == 1 { "dci_p3" } else { "srgb" }.into();
            }
            Hit::DriftPhysics => {
                self.driftwm_effects.physics.enabled = !self.driftwm_effects.physics.enabled;
            }
            Hit::DriftDither => {
                self.driftwm_effects.color.dither = !self.driftwm_effects.color.dither;
            }
            _ => return,
        }
        self.driftwm_changed();
    }

    pub(super) fn driftwm_drag(&mut self, hit: Hit, x: f64) {
        if !lobster_common::compositor::window_effects_available() {
            return;
        }
        let Some(rect) = self.hit_rect(hit) else {
            return;
        };
        let position = widgets::slider_value(rect, x);
        let value = |min: f64, max: f64| min + position * (max - min);
        match hit {
            Hit::DriftIntensity => self.driftwm_effects.shader.intensity = value(0.0, 1.0) as f32,
            Hit::DriftRestitution => {
                self.driftwm_effects.physics.restitution = value(0.0, 1.0) as f32
            }
            Hit::DriftDamping => self.driftwm_effects.physics.damping = value(0.0, 20.0) as f32,
            Hit::DriftGap => self.driftwm_effects.physics.gap = value(0.0, 64.0) as f32,
            Hit::DriftSaturation => self.driftwm_effects.color.saturation = value(0.0, 2.0) as f32,
            Hit::DriftContrast => self.driftwm_effects.color.contrast = value(0.0, 2.0) as f32,
            Hit::DriftGamma => self.driftwm_effects.color.gamma = value(0.1, 5.0) as f32,
            Hit::DriftSdrWhite => self.driftwm_effects.color.sdr_white = value(0.1, 10.0) as f32,
            _ => return,
        }
        self.driftwm_changed();
    }

    fn driftwm_changed(&mut self) {
        if !lobster_common::compositor::window_effects_available() {
            return;
        }
        self.driftwm_effects_dirty = true;
        self.driftwm_effects_rx = None;
        let effects = self.driftwm_effects.clone();
        self.send(StatusRequest::DriftWmEffects(effects));
    }
}
