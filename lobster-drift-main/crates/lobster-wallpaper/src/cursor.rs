//! Where the pointer is, for scripts that follow it.
//!
//! A wallpaper surface sits in the background layer and never receives `wl_pointer` events, so the
//! position comes from elsewhere. Three providers:
//! * [`NoCursor`]: none (`ctx.cursor.visible` is false).
//! * [`FileCursor`]: a file holding `x y visible` (for example written by any tool or script).
//! * [`DriftwmCursor`]: driftwm's IPC (`driftwm msg cursor`), which keeps working when the canvas is
//!   panned or zoomed because it reports the pointer on the output, in screen pixels.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// A pointer sample in the wallpaper's own pixel space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    pub x: f32,
    pub y: f32,
}

pub trait CursorSource {
    /// Current pointer position, or `None` when it is unknown (for example, outside this output).
    fn sample(&mut self) -> Option<Pointer>;
}

pub struct NoCursor;

impl CursorSource for NoCursor {
    fn sample(&mut self) -> Option<Pointer> {
        None
    }
}

pub struct FileCursor {
    pub path: PathBuf,
}

impl CursorSource for FileCursor {
    fn sample(&mut self) -> Option<Pointer> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let mut it = text.split_whitespace();
        let x: f32 = it.next()?.parse().ok()?;
        let y: f32 = it.next()?.parse().ok()?;
        let visible = it.next().map(|v| v != "0").unwrap_or(true);
        visible.then_some(Pointer { x, y })
    }
}

/// Reads driftwm's `Cursor` reply: `{"Ok":{"Cursor":{"x":..,"y":..,"output":..}}}`.
pub struct DriftwmCursor {
    socket: PathBuf,
}

impl DriftwmCursor {
    /// The socket of the running driftwm, or `None` when no driftwm is running.
    pub fn connect_default() -> Option<DriftwmCursor> {
        let socket = match std::env::var_os("DRIFTWM_SOCKET") {
            Some(p) => PathBuf::from(p),
            None => {
                let display = std::env::var("WAYLAND_DISPLAY").ok()?;
                let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
                PathBuf::from(runtime).join("driftwm").join(format!("ipc-{display}.sock"))
            }
        };
        socket.exists().then_some(DriftwmCursor { socket })
    }
}

/// Parse a driftwm reply line into a pointer position.
pub fn parse_driftwm_cursor(line: &str) -> Option<Pointer> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let c = v.get("Ok")?.get("Cursor")?;
    Some(Pointer { x: c.get("x")?.as_f64()? as f32, y: c.get("y")?.as_f64()? as f32 })
}

impl CursorSource for DriftwmCursor {
    fn sample(&mut self) -> Option<Pointer> {
        let mut stream = UnixStream::connect(&self.socket).ok()?;
        stream.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
        stream.set_write_timeout(Some(Duration::from_millis(200))).ok()?;
        writeln!(stream, "\"Cursor\"").ok()?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        parse_driftwm_cursor(line.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_driftwm_reply() {
        let p = parse_driftwm_cursor(r#"{"Ok":{"Cursor":{"x":2600.5,"y":12.0,"output":"DP-1"}}}"#).unwrap();
        assert_eq!((p.x, p.y), (2600.5, 12.0));
        assert!(parse_driftwm_cursor(r#"{"Err":"no pointer"}"#).is_none());
    }

    #[test]
    fn file_cursor_reads_position_and_visibility() {
        let path = std::env::temp_dir().join(format!("pw-cursor-{}", std::process::id()));
        std::fs::write(&path, "10 20 1").unwrap();
        assert_eq!(FileCursor { path: path.clone() }.sample(), Some(Pointer { x: 10.0, y: 20.0 }));
        std::fs::write(&path, "10 20 0").unwrap();
        assert_eq!(FileCursor { path: path.clone() }.sample(), None);
        let _ = std::fs::remove_file(path);
    }
}
