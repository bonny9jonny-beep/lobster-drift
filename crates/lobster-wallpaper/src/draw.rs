//! The draw list: what a script asks for in one frame, and how colours are written.
//!
//! Scripts never touch pixels. They append commands to a [`DrawList`]; the renderer draws the list
//! in layer order once the frame is done. That keeps scripts simple and keeps the renderer the only
//! code that writes pixels.

use anyhow::{anyhow, Result};

/// Straight (non-premultiplied) RGBA, each channel in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

    /// Parse `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn parse(s: &str) -> Result<Rgba> {
        let hex = s.strip_prefix('#').ok_or_else(|| anyhow!("colour '{s}' must start with '#'"))?;
        let byte = |i: usize| -> Result<u8> {
            u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| anyhow!("bad colour '{s}'"))
        };
        let (r, g, b, a) = match hex.len() {
            3 => {
                let d = |c: char| -> Result<u8> {
                    let v = c.to_digit(16).ok_or_else(|| anyhow!("bad colour '{s}'"))? as u8;
                    Ok(v * 17)
                };
                let cs: Vec<char> = hex.chars().collect();
                (d(cs[0])?, d(cs[1])?, d(cs[2])?, 255)
            }
            6 => (byte(0)?, byte(2)?, byte(4)?, 255),
            8 => (byte(0)?, byte(2)?, byte(4)?, byte(6)?),
            _ => return Err(anyhow!("colour '{s}' must be #rgb, #rrggbb or #rrggbbaa")),
        };
        Ok(Rgba { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 })
    }

    pub fn with_alpha(self, alpha: f32) -> Rgba {
        Rgba { a: (self.a * alpha).clamp(0.0, 1.0), ..self }
    }
}

/// Horizontal glitch applied to ASCII rows: a fraction of rows is shifted by up to `shift` pixels,
/// and the red and blue channels are split by `split` pixels (chromatic offset).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glitch {
    pub intensity: f32,
    pub shift: f32,
    pub split: f32,
    /// Changing the seed changes which rows glitch (animate it to make the glitch move).
    pub seed: u32,
}

/// One thing to draw. Coordinates are pixels, origin top-left.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Rect { x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba },
    Circle { x: f32, y: f32, r: f32, color: Rgba },
    Text { x: f32, y: f32, size: f32, text: String, color: Rgba },
    Ascii { x: f32, y: f32, cell: f32, rows: Vec<String>, color: Rgba, glitch: Option<Glitch> },
    Sprite { path: std::path::PathBuf, x: f32, y: f32, w: Option<f32>, h: Option<f32>, rot_deg: f32, scale: f32, alpha: f32 },
    /// The procedural eye, drawn as coloured glyphs filling the box `x, y, w, h`.
    Eye { x: f32, y: f32, w: f32, h: f32, params: Box<crate::eye::EyeParams> },
}

/// Commands for one frame, each tagged with a layer `z` (higher draws later).
#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub items: Vec<(i32, Command)>,
    /// Background set by the script for this frame (replaces the manifest's default).
    pub background: Option<BackgroundCmd>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BackgroundCmd {
    Color(Rgba),
    Image(std::path::PathBuf),
    /// A folder of numbered PNG frames played as a looping video, `fps` frames per second.
    Frames { dir: std::path::PathBuf, fps: f32 },
    /// Pan in pixels for the background image or frames.
    Pan { x: f32, y: f32 },
    /// A video file, looped by the `lobster-video` decoder.
    Video(std::path::PathBuf),
}

impl DrawList {
    pub fn push(&mut self, z: i32, cmd: Command) {
        self.items.push((z, cmd));
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.background = None;
    }

    /// Commands in draw order: by layer, then in the order the script issued them.
    pub fn ordered(&self) -> Vec<&Command> {
        let mut idx: Vec<usize> = (0..self.items.len()).collect();
        idx.sort_by_key(|&i| (self.items[i].0, i));
        idx.into_iter().map(|i| &self.items[i].1).collect()
    }
}

/// Deterministic hash of integers to 0..1 (used for glitch rows; same inputs, same output).
pub fn hash01(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65536.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colours() {
        assert_eq!(Rgba::parse("#000").unwrap(), Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
        let c = Rgba::parse("#ff000080").unwrap();
        assert!((c.r - 1.0).abs() < 1e-6 && c.g == 0.0 && (c.a - 128.0 / 255.0).abs() < 1e-3);
        assert!(Rgba::parse("ff0000").is_err());
        assert!(Rgba::parse("#12345").is_err());
    }

    #[test]
    fn layers_order_stably() {
        let mut dl = DrawList::default();
        let c = Rgba::BLACK;
        dl.push(2, Command::Circle { x: 0.0, y: 0.0, r: 1.0, color: c });
        dl.push(0, Command::Circle { x: 1.0, y: 0.0, r: 1.0, color: c });
        dl.push(2, Command::Circle { x: 2.0, y: 0.0, r: 1.0, color: c });
        let xs: Vec<f32> = dl.ordered().iter().map(|cmd| match cmd {
            Command::Circle { x, .. } => *x,
            _ => -1.0,
        }).collect();
        assert_eq!(xs, vec![1.0, 0.0, 2.0]);
    }

    #[test]
    fn hash_is_deterministic_and_in_range() {
        assert_eq!(hash01(3, 7), hash01(3, 7));
        for i in 0..100 {
            let h = hash01(i, 42);
            assert!((0.0..1.0).contains(&h));
        }
    }
}
