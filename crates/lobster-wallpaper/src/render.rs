//! Pixels: draws a [`DrawList`] onto a premultiplied RGBA canvas (tiny-skia), with text and ASCII
//! glyphs rasterised by fontdue. CPU only: one canvas, a small glyph cache, decoded sprites and the
//! current background frame. Nothing else is kept in memory.

use std::collections::HashMap;
use std::rc::Rc;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use fontdue::{Font, FontSettings};
use tiny_skia::{Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

use crate::draw::{hash01, Command, DrawList, Glitch, Rgba};

/// A rasterized glyph: its metrics and coverage bitmap.
type Glyph = Rc<(fontdue::Metrics, Vec<u8>)>;

/// The background for this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    Color(Rgba),
    Image(PathBuf),
    Frames { dir: PathBuf, fps: f32 },
    /// A video file, looped and cropped to cover the screen by the `lobster-video` decoder.
    Video(PathBuf),
}

/// A read-only view of the decoder's shared frame memory.
struct FrameMemory {
    ptr: *const u8,
    len: usize,
}

impl FrameMemory {
    fn map(fd: std::os::fd::BorrowedFd<'_>, len: usize) -> Option<FrameMemory> {
        use std::os::fd::AsRawFd;
        // SAFETY: a read-only shared mapping of the decoder's memory file, unmapped in Drop.
        let ptr = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_SHARED, fd.as_raw_fd(), 0) };
        (ptr != libc::MAP_FAILED).then(|| FrameMemory { ptr: ptr as *const u8, len })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the mapping is `len` bytes and stays valid until Drop.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for FrameMemory {
    fn drop(&mut self) {
        // SAFETY: unmapping exactly the region mapped in `map`.
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.len);
        }
    }
}

/// A running video: the decoder, its frame memory, and the slot currently on the screen.
struct Playing {
    path: PathBuf,
    stream: lobster_common::video::VideoStream,
    memory: FrameMemory,
    shown: Option<u32>,
}

pub struct Renderer {
    pub width: u32,
    pub height: u32,
    canvas: Pixmap,
    font: Option<Font>,
    /// Rasterised glyphs, shared: a lookup hands out a reference count, not a copy of the bitmap.
    glyphs: HashMap<(char, u32), Glyph>,
    sprites: HashMap<PathBuf, Pixmap>,
    /// Frame folder listing, sorted, read once per folder.
    frame_lists: HashMap<PathBuf, Vec<PathBuf>>,
    playing: Option<Playing>,
    /// Decoded background pictures, least recently used first, within `cache_budget` bytes.
    /// A short looping video stays entirely in memory after its first pass.
    pictures: Vec<(PathBuf, Pixmap)>,
    cache_budget: usize,
    pan: (f32, f32),
}

impl Renderer {
    pub fn new(width: u32, height: u32, font_bytes: Option<&[u8]>, cache_bytes: usize) -> Result<Renderer> {
        let canvas = Pixmap::new(width, height).ok_or_else(|| anyhow!("bad size {width}x{height}"))?;
        let font = match font_bytes {
            Some(b) => Some(Font::from_bytes(b, FontSettings::default()).map_err(|e| anyhow!("font: {e}"))?),
            None => None,
        };
        Ok(Renderer {
            width,
            height,
            canvas,
            font,
            glyphs: HashMap::new(),
            sprites: HashMap::new(),
            frame_lists: HashMap::new(),
            playing: None,
            pictures: Vec::new(),
            cache_budget: cache_bytes,
            pan: (0.0, 0.0),
        })
    }

    pub fn set_pan(&mut self, x: f32, y: f32) {
        self.pan = (x, y);
    }

    /// Render one frame: background first, then the commands in layer order. Returns the canvas.
    pub fn render(&mut self, bg: &Background, list: &DrawList, time: f64) -> Result<&Pixmap> {
        self.canvas.fill(Color::TRANSPARENT);
        self.draw_background(bg, time)?;
        for cmd in list.ordered() {
            self.draw_command(cmd)?;
        }
        Ok(&self.canvas)
    }

    pub fn canvas(&self) -> &Pixmap {
        &self.canvas
    }

    fn draw_background(&mut self, bg: &Background, time: f64) -> Result<()> {
        match bg {
            Background::Color(c) => {
                let col = color(*c);
                self.canvas.fill(col);
            }
            Background::Image(path) => {
                let idx = self.load_background(path.clone())?;
                blit_cover(&mut self.canvas, &self.pictures[idx].1, self.pan);
            }
            Background::Video(path) => self.draw_video(path.clone())?,
            Background::Frames { dir, fps } => {
                let frames = self.frame_list(dir)?;
                if frames.is_empty() {
                    return Err(anyhow!("background frames: {:?} has no PNG files", dir));
                }
                let idx = ((time * *fps as f64).floor() as usize) % frames.len();
                let idx = self.load_background(frames[idx].clone())?;
                blit_cover(&mut self.canvas, &self.pictures[idx].1, self.pan);
            }
        }
        Ok(())
    }

    /// The decoded picture at `path`, from the cache when possible. A hit moves it to the back of
    /// the queue; a miss decodes it and evicts the oldest pictures until the budget fits again.
    fn load_background(&mut self, path: PathBuf) -> Result<usize> {
        if let Some(i) = self.pictures.iter().position(|(p, _)| *p == path) {
            let entry = self.pictures.remove(i);
            self.pictures.push(entry);
        } else {
            let img = Pixmap::load_png(&path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            self.pictures.push((path, img));
            while self.pictures.len() > 1 && self.cache_bytes() > self.cache_budget {
                self.pictures.remove(0);
            }
        }
        Ok(self.pictures.len() - 1)
    }

    /// Show the video's current frame. The decoder runs in its own process; this only takes the
    /// frame that is due and copies it into the canvas (BGRA from the decoder, RGBA for us).
    fn draw_video(&mut self, path: PathBuf) -> Result<()> {
        let (w, h) = (self.width as i32, self.height as i32);
        let reopen = match &self.playing {
            Some(p) => p.path != path || p.stream.width != w || p.stream.height != h,
            None => true,
        };
        if reopen {
            self.playing = None; // stops the old decoder
            let stream = lobster_common::video::VideoStream::open(&path, w, h, false)
                .ok_or_else(|| anyhow!("cannot start the video decoder for {}", path.display()))?;
            let memory = FrameMemory::map(std::os::fd::AsFd::as_fd(stream.memory()), stream.pool_size() as usize)
                .ok_or_else(|| anyhow!("cannot map the video frames"))?;
            self.playing = Some(Playing { path, stream, memory, shown: None });
        }
        let Some(p) = self.playing.as_mut() else { return Ok(()) };
        p.stream.pump();
        if let Some(slot) = p.stream.take_due(std::time::Instant::now()) {
            if let Some(old) = p.shown.replace(slot) {
                if old != slot {
                    p.stream.release(old);
                }
            }
        }
        match p.shown {
            Some(slot) => {
                let frame_len = (self.width * self.height * 4) as usize;
                let start = slot as usize * frame_len;
                let src = &p.memory.bytes()[start..start + frame_len];
                for (dst, s) in self.canvas.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
                    dst[0] = s[2];
                    dst[1] = s[1];
                    dst[2] = s[0];
                    dst[3] = 255;
                }
            }
            None => self.canvas.fill(color(Rgba::BLACK)),
        }
        Ok(())
    }

    /// Bytes held by the picture cache, and how many pictures it holds.
    pub fn cache_bytes(&self) -> usize {
        self.pictures.iter().map(|(_, p)| p.data().len()).sum()
    }

    pub fn cache_len(&self) -> usize {
        self.pictures.len()
    }

    fn frame_list(&mut self, dir: &Path) -> Result<Vec<PathBuf>> {
        if let Some(list) = self.frame_lists.get(dir) {
            return Ok(list.clone());
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
            .collect();
        files.sort();
        self.frame_lists.insert(dir.to_path_buf(), files.clone());
        Ok(files)
    }

    fn draw_command(&mut self, cmd: &Command) -> Result<()> {
        match cmd {
            Command::Rect { x, y, w, h, radius, color: c } => {
                if *w <= 0.0 || *h <= 0.0 {
                    return Ok(());
                }
                let path = rounded_rect(*x, *y, *w, *h, *radius);
                self.fill_path(&path, *c);
            }
            Command::Circle { x, y, r, color: c } => {
                if *r <= 0.0 {
                    return Ok(());
                }
                let mut pb = PathBuilder::new();
                pb.push_circle(*x, *y, *r);
                if let Some(p) = pb.finish() {
                    self.fill_path(&p, *c);
                }
            }
            Command::Text { x, y, size, text, color: c } => {
                self.draw_text_line(*x, *y, *size, text, *c, 0.0);
            }
            Command::Ascii { x, y, cell, rows, color: c, glitch } => {
                self.draw_ascii(*x, *y, *cell, rows, *c, *glitch);
            }
            Command::Sprite { path, x, y, w, h, rot_deg, scale, alpha } => {
                self.draw_sprite(path, *x, *y, *w, *h, *rot_deg, *scale, *alpha)?;
            }
            Command::Eye { x, y, w, h, params } => {
                let pic = crate::eye::render(params);
                self.draw_eye(*x, *y, *w, *h, &pic);
            }
        }
        Ok(())
    }

    fn fill_path(&mut self, path: &tiny_skia::Path, c: Rgba) {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(color(c));
        self.canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    fn glyph(&mut self, ch: char, size: f32) -> Option<Rc<(fontdue::Metrics, Vec<u8>)>> {
        let font = self.font.as_ref()?;
        let key = (ch, (size * 4.0) as u32);
        if let Some(g) = self.glyphs.get(&key) {
            return Some(Rc::clone(g));
        }
        let (m, bitmap) = font.rasterize(ch, size);
        let g = Rc::new((m, bitmap));
        self.glyphs.insert(key, Rc::clone(&g));
        Some(g)
    }

    /// Draw one line of text with its top-left at `(x, y)`; `dx` shifts the whole line.
    fn draw_text_line(&mut self, x: f32, y: f32, size: f32, text: &str, c: Rgba, dx: f32) {
        let Some(ascent) = self.font.as_ref().and_then(|f| f.horizontal_line_metrics(size)).map(|m| m.ascent) else {
            return;
        };
        let baseline = y + ascent;
        let mut pen = x + dx;
        for ch in text.chars() {
            let Some(g) = self.glyph(ch, size) else { return };
            let (m, bitmap) = &*g;
            let top = baseline - (m.ymin as f32 + m.height as f32);
            self.blit_coverage(pen + m.xmin as f32, top, m.width, m.height, bitmap, c);
            pen += m.advance_width;
        }
    }

    /// Composite a coverage bitmap (one byte per pixel) in colour `c` at `(x, y)`.
    fn blit_coverage(&mut self, x: f32, y: f32, w: usize, h: usize, cov: &[u8], c: Rgba) {
        let (cw, ch) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let (x0, y0) = (x.round() as i32, y.round() as i32);
        let data = self.canvas.data_mut();
        for row in 0..h {
            let py = y0 + row as i32;
            if py < 0 || py >= ch {
                continue;
            }
            for col in 0..w {
                let px = x0 + col as i32;
                if px < 0 || px >= cw {
                    continue;
                }
                let a = cov[row * w + col] as f32 / 255.0 * c.a;
                if a <= 0.0 {
                    continue;
                }
                let i = ((py * cw + px) * 4) as usize;
                let inv = 1.0 - a;
                for (k, cc) in [c.r, c.g, c.b].into_iter().enumerate() {
                    let dst = data[i + k] as f32 / 255.0;
                    data[i + k] = ((cc * a + dst * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                let da = data[i + 3] as f32 / 255.0;
                data[i + 3] = ((a + da * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    fn draw_ascii(&mut self, x: f32, y: f32, size: f32, rows: &[String], c: Rgba, glitch: Option<Glitch>) {
        let Some(font) = self.font.as_ref() else { return };
        let cell_w = font.metrics('M', size).advance_width;
        let line_h = size * 1.2;
        for (r, line) in rows.iter().enumerate() {
            let mut dx = 0.0;
            let mut split = 0.0;
            if let Some(g) = glitch {
                if hash01(r as u32, g.seed) < g.intensity {
                    dx = (hash01(r as u32, g.seed.wrapping_add(7)) * 2.0 - 1.0) * g.shift;
                }
                split = g.split;
            }
            let ly = y + r as f32 * line_h;
            if split > 0.0 {
                // Chromatic offset: red and blue ghosts either side of the main row.
                let red = Rgba { g: 0.0, b: 0.0, ..c };
                let blue = Rgba { r: 0.0, g: 0.0, ..c };
                self.draw_ascii_row(x, ly, size, cell_w, line, red, dx - split);
                self.draw_ascii_row(x, ly, size, cell_w, line, blue, dx + split);
            }
            self.draw_ascii_row(x, ly, size, cell_w, line, c, dx);
        }
    }

    fn draw_ascii_row(&mut self, x: f32, y: f32, size: f32, cell_w: f32, line: &str, c: Rgba, dx: f32) {
        let Some(ascent) = self.font.as_ref().and_then(|f| f.horizontal_line_metrics(size)).map(|m| m.ascent) else {
            return;
        };
        let baseline = y + ascent;
        for (col, ch) in line.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let Some(g) = self.glyph(ch, size) else { return };
            let (m, bitmap) = &*g;
            // Centre each glyph in its cell, so proportional fallback glyphs still line up.
            let gx = x + dx + col as f32 * cell_w + (cell_w - m.advance_width) / 2.0 + m.xmin as f32;
            let top = baseline - (m.ymin as f32 + m.height as f32);
            self.blit_coverage(gx, top, m.width, m.height, bitmap, c);
        }
    }

    /// Draw an eye [`Picture`] into the box `(x, y, w, h)`: one glyph per cell, in the cell's colour.
    fn draw_eye(&mut self, x: f32, y: f32, w: f32, h: f32, pic: &crate::eye::Picture) {
        let cell_w = w / pic.cols as f32;
        let cell_h = h / pic.rows as f32;
        let size = (cell_h / 1.2).max(1.0);
        let Some(font) = self.font.as_ref() else { return };
        let ascent = font.horizontal_line_metrics(size).map(|m| m.ascent).unwrap_or(size * 0.8);
        // Look each glyph up once per frame, not once per cell: the eye uses a handful of glyphs.
        let mut glyphs: Vec<Option<Glyph>> = vec![None; 256];
        for &ch in &pic.chars {
            if ch != b' ' && glyphs[ch as usize].is_none() {
                glyphs[ch as usize] = self.glyph(ch as char, size);
            }
        }
        for r in 0..pic.rows {
            let baseline = y + r as f32 * cell_h + ascent;
            for c in 0..pic.cols {
                let i = r * pic.cols + c;
                let ch = pic.chars[i];
                if ch == b' ' {
                    continue;
                }
                let Some(g) = &glyphs[ch as usize] else { return };
                let (m, bitmap) = &**g;
                let [cr, cg, cb] = pic.colors[i];
                let col = Rgba { r: cr as f32 / 255.0, g: cg as f32 / 255.0, b: cb as f32 / 255.0, a: 1.0 };
                let gx = x + c as f32 * cell_w + (cell_w - m.advance_width) / 2.0 + m.xmin as f32;
                let top = baseline - (m.ymin as f32 + m.height as f32);
                self.blit_coverage(gx, top, m.width, m.height, bitmap, col);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sprite(&mut self, path: &Path, x: f32, y: f32, w: Option<f32>, h: Option<f32>, rot: f32, scale: f32, alpha: f32) -> Result<()> {
        if !self.sprites.contains_key(path) {
            let pm = Pixmap::load_png(path).map_err(|e| anyhow!("sprite {}: {e}", path.display()))?;
            self.sprites.insert(path.to_path_buf(), pm);
        }
        let sprite = &self.sprites[path];
        let (sw, sh) = (sprite.width() as f32, sprite.height() as f32);
        let sx = w.map(|w| w / sw).unwrap_or(scale);
        let sy = h.map(|h| h / sh).unwrap_or(scale);
        // Anchor at the sprite's centre: move it to the origin, scale and rotate, then place it.
        let t = Transform::from_translate(-sw / 2.0, -sh / 2.0)
            .post_scale(sx, sy)
            .post_rotate(rot)
            .post_translate(x, y);
        let paint = PixmapPaint { opacity: alpha, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        let sprite = self.sprites[path].clone();
        self.canvas.draw_pixmap(0, 0, sprite.as_ref(), &paint, t, None);
        Ok(())
    }
}

/// Scale `img` to cover `canvas` (keeping its aspect ratio), then pan. A few percent of extra size
/// keeps the picture's edge out of view while it pans.
fn blit_cover(canvas: &mut Pixmap, img: &Pixmap, pan: (f32, f32)) {
    let (cw, ch) = (canvas.width() as f32, canvas.height() as f32);
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let s = (cw / iw).max(ch / ih) * 1.06;
    let (dx, dy) = ((cw - iw * s) / 2.0 + pan.0, (ch - ih * s) / 2.0 + pan.1);
    let t = Transform::from_scale(s, s).post_translate(dx, dy);
    canvas.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint::default(), t, None);
}

fn color(c: Rgba) -> Color {
    Color::from_rgba(c.r, c.g, c.b, c.a).unwrap_or(Color::BLACK)
}

/// A rectangle with rounded corners, as one path (overlapping pieces fill once).
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    let r = r.clamp(0.0, (w.min(h)) / 2.0);
    if r <= 0.0 {
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            pb.push_rect(rect);
        }
    } else {
        // Three overlapping rectangles and four corner circles: the union is the rounded shape.
        for rect in [
            Rect::from_xywh(x + r, y, w - 2.0 * r, h),
            Rect::from_xywh(x, y + r, w, h - 2.0 * r),
        ].into_iter().flatten() {
            pb.push_rect(rect);
        }
        for (cx, cy) in [(x + r, y + r), (x + w - r, y + r), (x + r, y + h - r), (x + w - r, y + h - r)] {
            pb.push_circle(cx, cy, r);
        }
    }
    pb.finish().unwrap_or_else(|| PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap()))
}
