// Scope all requests to live descriptors. Even an abnormal exit releases them.
use std::time::Duration;
use x11rb::protocol::screensaver::ConnectionExt;
use x11rb::rust_connection::RustConnection;
use zbus::{blocking::connection::Builder, zvariant::OwnedFd};

const REASON: &str = "Photo booth in use";
const TIMEOUT: Duration = Duration::from_secs(2);

fn display() -> Result<RustConnection, Box<dyn std::error::Error>> {
    let (conn, _) = x11rb::connect(None)?;
    conn.screensaver_query_version(1, 1)?.reply()?;
    conn.screensaver_suspend(1)?.check()?;
    Ok(conn)
}

fn idle() -> zbus::Result<OwnedFd> {
    let bus = Builder::system()?.method_timeout(TIMEOUT).build()?;
    let reply = bus.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        Some("org.freedesktop.login1.Manager"),
        "Inhibit",
        &("idle", "Snapbooth", REASON, "block"),
    )?;
    reply.body().deserialize()
}

fn desktop() -> zbus::Result<zbus::blocking::Connection> {
    let bus = Builder::session()?.method_timeout(TIMEOUT).build()?;
    bus.call_method(
        Some("org.freedesktop.ScreenSaver"),
        "/org/freedesktop/ScreenSaver",
        Some("org.freedesktop.ScreenSaver"),
        "Inhibit",
        &("Snapbooth", REASON),
    )?;
    Ok(bus)
}

pub fn hold() -> (
    Option<RustConnection>,
    Option<OwnedFd>,
    Option<zbus::blocking::Connection>,
) {
    let x11 = std::env::var_os("DISPLAY").and_then(|_| {
        display()
            .map_err(|e| eprintln!("X11 idle inhibition: {e}"))
            .ok()
    });
    let system = idle()
        .map_err(|e| eprintln!("System idle inhibition: {e}"))
        .ok();
    let session = if x11.is_none() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        desktop()
            .map_err(|e| eprintln!("Desktop idle inhibition: {e}"))
            .ok()
    } else {
        None
    };
    (x11, system, session)
}
