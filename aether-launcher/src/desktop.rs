//! Linux desktop integration. No idle timer or synthetic input.
use dbus::blocking::Connection;
use std::{
    io,
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::MetadataExt,
            net::{SocketAddr, UnixListener, UnixStream},
        },
    },
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, OnceLock,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);

// Abstract sockets are released by the kernel, including on crashes. Keep the
// listener in the original process and never inherit it across exec.
fn bind(addr: &SocketAddr) -> io::Result<Option<UnixListener>> {
    match UnixListener::bind_addr(addr) {
        Ok(listener) => Ok(Some(listener)),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            // A Tauri restart spawns its replacement immediately before exiting.
            thread::sleep(Duration::from_millis(180));
            match UnixListener::bind_addr(addr) {
                Ok(listener) => Ok(Some(listener)),
                Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                    UnixStream::connect_addr(addr)?;
                    Ok(None)
                }
                Err(e) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}
pub fn primary() -> io::Result<Option<UnixListener>> {
    let uid = std::fs::metadata("/proc/self")?.uid();
    let session = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let name = format!("aether-{uid}-{}", crate::launch::digest(session.as_bytes()));
    bind(&SocketAddr::from_abstract_name(name)?)
}
pub fn attach(app: AppHandle, listener: UnixListener) {
    let _ = APP.set(app.clone());
    thread::spawn(move || {
        for request in listener.incoming() {
            if request.is_err() {
                break;
            }
            let _ = crate::open_main_window(&app);
        }
    });
}
pub fn opened() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}
const TIMEOUT: Duration = Duration::from_millis(1200);
const SCREEN: &str = "org.freedesktop.ScreenSaver";
const POWER: &str = "org.freedesktop.PowerManagement.Inhibit";
struct Cookie {
    service: &'static str,
    path: &'static str,
    value: u32,
}
pub struct Gaming {
    bus: Connection,
    cookies: Vec<Cookie>,
    _cancel: Option<mpsc::Sender<()>>,
}
impl Gaming {
    fn request(&mut self, service: &'static str, paths: &[&'static str]) -> bool {
        for &path in paths {
            let proxy = self.bus.with_proxy(service, path, TIMEOUT);
            let reply: Result<(u32,), dbus::Error> = proxy.method_call(
                service,
                "Inhibit",
                ("Aether Launcher", "Game sedang berjalan"),
            );
            if let Ok((value,)) = reply {
                self.cookies.push(Cookie {
                    service,
                    path,
                    value,
                });
                return true;
            }
        }
        false
    }
    fn tray(&mut self) {
        let proxy = self
            .bus
            .with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", TIMEOUT);
        let watcher: Result<(bool,), dbus::Error> = proxy.method_call(
            "org.freedesktop.DBus",
            "NameHasOwner",
            ("org.kde.StatusNotifierWatcher",),
        );
        if !matches!(watcher, Ok((true,))) {
            return;
        }
        let Some(app) = APP.get() else { return };
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let generation = GENERATION.load(Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self._cancel = Some(tx);
        thread::spawn(move || {
            if matches!(
                rx.recv_timeout(Duration::from_secs(3)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) && generation == GENERATION.load(Ordering::Relaxed)
            {
                // Destroy WebKit so a background game does not compete with a hidden webview.
                let _ = window.destroy();
            }
        });
    }
    pub fn begin(prevent: bool, tray: bool) -> (Option<Self>, String) {
        if !prevent && !tray {
            return (None, "Game berjalan.".into());
        }
        let Ok(bus) = Connection::new_session() else {
            return (
                None,
                "Game berjalan. D-Bus tidak tersedia, periksa pengaturan daya.".into(),
            );
        };
        let mut guard = Self {
            bus,
            cookies: vec![],
            _cancel: None,
        };
        let message = if prevent {
            let screen = guard.request(SCREEN, &["/org/freedesktop/ScreenSaver", "/ScreenSaver"]);
            let power = guard.request(
                POWER,
                &[
                    "/org/freedesktop/PowerManagement/Inhibit",
                    "/org/freedesktop/PowerManagement",
                ],
            );
            match (screen, power) {
                (true, true) => "Game berjalan. Kunci otomatis dan sleep dicegah.",
                (true, false) => {
                    "Game berjalan. Kunci otomatis dicegah, sleep belum terkonfirmasi."
                }
                (false, true) => {
                    "Game berjalan. Sleep dicegah, kunci otomatis belum terkonfirmasi."
                }
                _ => "Game berjalan. Desktop tidak menerima permintaan pencegahan idle.",
            }
        } else {
            "Game berjalan."
        };
        if tray {
            guard.tray()
        }
        (Some(guard), message.into())
    }
}
impl Drop for Gaming {
    fn drop(&mut self) {
        self._cancel.take();
        for cookie in self.cookies.drain(..) {
            let proxy = self.bus.with_proxy(cookie.service, cookie.path, TIMEOUT);
            let _: Result<(), dbus::Error> =
                proxy.method_call(cookie.service, "UnInhibit", (cookie.value,));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_window_owner_and_clean_restart() {
        let addr =
            SocketAddr::from_abstract_name(format!("aether-test-{}", std::process::id())).unwrap();
        let first = bind(&addr).unwrap().unwrap();
        assert!(bind(&addr).unwrap().is_none());
        first.set_nonblocking(true).unwrap();
        drop(first.accept().unwrap());
        drop(first);
        assert!(bind(&addr).unwrap().is_some());
    }
    #[test]
    fn opt_out_needs_no_desktop() {
        assert!(Gaming::begin(false, false).0.is_none())
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires tests/power.py in a private D-Bus session"]
fn inhibitor_lifetime() {
    assert_eq!(std::env::var("AETHER_TEST_BUS").as_deref(), Ok("1"));
    let first = Gaming::begin(true, false).0.unwrap();
    let second = Gaming::begin(true, false).0.unwrap();
    assert_eq!(first.cookies.len(), 2);
    drop(first);
    assert_eq!(second.cookies.len(), 2);
    drop(second);
}
