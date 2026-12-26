//! A stand-in for `busctl call` in the portal tests: calls the portal backend's
//! `RetrieveSecret(o sha{sv})` on the private bus named by the first argument, with fd 3 as the
//! reply pipe (the daemon writes the key there). Copied under the name `xdg-desktop-portal` so
//! the daemon sees a caller of that name, as it would see the real portal. Prints `ua{sv} CODE`
//! and exits 0 on a reply; exits 1 when the call is refused.
//!
//! busctl cannot do this on every systemd: its `h` argument fails with "UNIX file descriptor not
//! supported" on the private bus. zbus passes the fd itself.

use std::collections::HashMap;
use std::os::fd::{FromRawFd, OwnedFd};

use zbus::blocking::connection::Builder;
use zbus::zvariant::{ObjectPath, OwnedFd as ZFd, OwnedValue, Value};

fn main() {
    let mut args = std::env::args().skip(1);
    let address = args.next().expect("bus address");
    let app = args.next().expect("app id");
    // The pipe's write end, passed by the test as fd 3.
    let reply = unsafe { OwnedFd::from_raw_fd(3) };
    let conn = Builder::address(address.as_str()).unwrap().build().expect("connect to the private bus");
    let path = ObjectPath::try_from("/r/1").unwrap();
    let body = (path, app.as_str(), ZFd::from(reply), HashMap::<&str, Value>::new());
    match conn.call_method(
        Some("org.freedesktop.impl.portal.desktop.lobster.secret"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.impl.portal.Secret"),
        "RetrieveSecret",
        &body,
    ) {
        Ok(msg) => {
            let (code, _results): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize().expect("reply");
            println!("ua{{sv}} {code}");
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
