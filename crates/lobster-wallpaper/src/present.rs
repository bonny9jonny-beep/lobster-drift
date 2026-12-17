//! Wayland presenter: shows a pack on the desktop's background layer.
//!
//! * A layer surface on `wlr-layer-shell`, layer `background`, covering the output.
//! * Two `wl_shm` buffers in one shared memory file. Each frame the engine renders into its own
//!   canvas, and that canvas is copied straight into a free buffer. The format is `Abgr8888`, whose
//!   bytes in memory are R, G, B, A: exactly tiny-skia's premultiplied RGBA. No PNG, no conversion.
//! * Pacing: the loop waits for the next frame time while answering the compositor's events
//!   (configure, buffer release, ping), so it never stalls the connection.
//!
//! Scope: one output (the compositor picks it). The surface is screen-fixed, so the pointer
//! position it receives from driftwm is already in its own pixel space.

use std::ffi::CString;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1};

use crate::cursor::CursorSource;
use crate::Engine;

#[derive(Default)]
struct Presenter {
    /// Size the compositor gave the surface (the whole output).
    size: Option<(u32, u32)>,
    closed: bool,
    formats: Vec<wl_shm::Format>,
    /// Per buffer: `true` while the compositor still holds it (until `wl_buffer.release`).
    busy: [bool; 2],
}

/// A shared-memory mapping of the two frame buffers.
struct ShmMap {
    ptr: *mut u8,
    len: usize,
}

impl ShmMap {
    /// Create an anonymous shared memory file of `len` bytes and map it.
    fn create(len: usize) -> Result<(ShmMap, OwnedFd)> {
        let name = CString::new("lobster-wallpaper").unwrap();
        // SAFETY: plain libc calls on a fresh fd; every result is checked.
        unsafe {
            let fd = libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 {
                bail!("memfd_create: {}", std::io::Error::last_os_error());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            if libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) != 0 {
                bail!("ftruncate: {}", std::io::Error::last_os_error());
            }
            let ptr = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0);
            if ptr == libc::MAP_FAILED {
                bail!("mmap: {}", std::io::Error::last_os_error());
            }
            Ok((ShmMap { ptr: ptr as *mut u8, len }, fd))
        }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is `len` bytes long, valid until Drop, and only this thread uses it.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for ShmMap {
    fn drop(&mut self) {
        // SAFETY: unmapping exactly the region we mapped.
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.len);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Presenter {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_compositor::WlCompositor, ()> for Presenter {
    fn event(_: &mut Self, _: &wl_compositor::WlCompositor, _: wl_compositor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_surface::WlSurface, ()> for Presenter {
    fn event(_: &mut Self, _: &wl_surface::WlSurface, _: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_shm::WlShm, ()> for Presenter {
    fn event(st: &mut Self, _: &wl_shm::WlShm, ev: wl_shm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_shm::Event::Format { format: WEnum::Value(f) } = ev {
            st.formats.push(f);
        }
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for Presenter {
    fn event(_: &mut Self, _: &wl_shm_pool::WlShmPool, _: wl_shm_pool::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

/// The user data of each buffer is its index, so a release can free the right slot.
impl Dispatch<wl_buffer::WlBuffer, usize> for Presenter {
    fn event(st: &mut Self, _: &wl_buffer::WlBuffer, ev: wl_buffer::Event, idx: &usize, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_buffer::Event::Release = ev {
            st.busy[*idx] = false;
        }
    }
}

impl Dispatch<ZwlrLayerShellV1, ()> for Presenter {
    fn event(_: &mut Self, _: &ZwlrLayerShellV1, _: zwlr_layer_shell_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Presenter {
    fn event(st: &mut Self, layer: &ZwlrLayerSurfaceV1, ev: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                layer.ack_configure(serial);
                if width > 0 && height > 0 {
                    st.size = Some((width, height));
                }
            }
            zwlr_layer_surface_v1::Event::Closed => st.closed = true,
            _ => {}
        }
    }
}

/// Pump the Wayland connection until `until`, answering events as they come.
fn pump(conn: &Connection, queue: &mut EventQueue<Presenter>, st: &mut Presenter, until: Instant) -> Result<()> {
    loop {
        queue.dispatch_pending(st)?;
        conn.flush()?;
        let now = Instant::now();
        if now >= until || st.closed {
            return Ok(());
        }
        match conn.prepare_read() {
            Some(guard) => {
                let timeout = (until - now).as_millis().min(i32::MAX as u128) as i32;
                let mut pfd = libc::pollfd { fd: conn.as_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: one valid pollfd, one entry.
                let ready = unsafe { libc::poll(&mut pfd, 1, timeout) };
                if ready > 0 && pfd.revents & libc::POLLIN != 0 {
                    guard.read()?;
                } else {
                    drop(guard);
                }
            }
            None => {
                // Events are already queued; the next loop iteration dispatches them.
            }
        }
    }
}

/// Show the pack on the background layer until the surface is closed (the compositor exits or
/// removes it). Reloads the pack when its files change.
pub fn run(pack_root: &Path, cursor: Box<dyn CursorSource>) -> Result<()> {
    let conn = Connection::connect_to_env().context("connecting to the Wayland display (is WAYLAND_DISPLAY set?)")?;
    let (globals, mut queue) = registry_queue_init::<Presenter>(&conn).context("reading the Wayland globals")?;
    let qh = queue.handle();
    let mut st = Presenter::default();

    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ()).context("wl_compositor")?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).context("wl_shm")?;
    let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ()).context("zwlr_layer_shell_v1 (is this a wlroots-style compositor?)")?;
    queue.roundtrip(&mut st)?; // collects the supported shm formats

    let format = if st.formats.contains(&wl_shm::Format::Xbgr8888) {
        wl_shm::Format::Xbgr8888
    } else if st.formats.contains(&wl_shm::Format::Abgr8888) {
        wl_shm::Format::Abgr8888
    } else {
        bail!("the compositor offers no RGBA shm format (have {:?})", st.formats);
    };

    let surface = compositor.create_surface(&qh, ());
    let layer = layer_shell.get_layer_surface(&surface, None, zwlr_layer_shell_v1::Layer::Background, "lobster-wallpaper".into(), &qh, ());
    layer.set_size(0, 0);
    layer.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    surface.commit();
    while st.size.is_none() && !st.closed {
        queue.blocking_dispatch(&mut st)?;
    }
    let (w, h) = st.size.ok_or_else(|| anyhow!("the compositor closed the wallpaper surface"))?;

    let mut engine = Engine::open(pack_root, w, h, cursor)?;
    let fps = engine.pack.limits().fps;
    let stride = w as usize * 4;
    let frame_bytes = stride * h as usize;
    let (mut map, fd) = ShmMap::create(frame_bytes * 2)?;
    let pool: wl_shm_pool::WlShmPool = shm.create_pool(fd.as_fd(), (frame_bytes * 2) as i32, &qh, ());
    let buffers: Vec<wl_buffer::WlBuffer> = (0..2)
        .map(|i| pool.create_buffer((i * frame_bytes) as i32, w as i32, h as i32, stride as i32, format, &qh, i))
        .collect();
    drop(fd);

    let frame_time = Duration::from_secs_f64(1.0 / fps as f64);
    let started = Instant::now();
    let mut next = started;
    let mut last_check = started;
    while !st.closed {
        if last_check.elapsed() >= Duration::from_millis(500) {
            engine.check_reload();
            last_check = Instant::now();
        }
        if let Some(i) = (0..2).find(|&i| !st.busy[i]) {
            if let Err(e) = engine.tick(started.elapsed().as_secs_f64()) {
                eprintln!("[lobster-wallpaper] frame: {e:#}");
            }
            let src = engine.renderer.canvas().data();
            map.bytes()[i * frame_bytes..(i + 1) * frame_bytes].copy_from_slice(src);
            surface.attach(Some(&buffers[i]), 0, 0);
            surface.damage_buffer(0, 0, w as i32, h as i32);
            surface.commit();
            st.busy[i] = true;
        }
        next += frame_time;
        let now = Instant::now();
        if next < now {
            next = now; // fell behind: do not try to catch up with a burst of frames
        }
        pump(&conn, &mut queue, &mut st, next)?;
    }
    Ok(())
}
