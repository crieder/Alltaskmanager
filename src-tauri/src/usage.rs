//! Nutzungsstatistik (Pfad `/atm/ping/v1`, Aufbau wie bei AllFileViewer).
//!
//! - Eigene Zufallskennung (UUID v4, 32 Hex-Zeichen, klein), nur dafür erzeugt und nur in
//!   `%LOCALAPPDATA%\at.foryou.solutions.alltaskmanager\statistik.json` gespeichert.
//! - Gesendet werden Produkt, Kennung, Version und die vollen Minuten Laufzeit seit der letzten
//!   angenommenen Meldung, beim Start und danach höchstens alle 3 Stunden, im Hintergrund.
//! - Antworten: 204 angenommen, 410 mit `widersprochen` (gesperrte Kennung) nie wieder senden,
//!   sonst später wieder.
//! - Testbauten melden nichts (`test_run`, nur zur Kompilierzeit festgelegt).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const HOST: &str = "software.solutions.foryou.at";
pub const PATH: &str = "/atm/ping/v1";
/// Obergrenze der Minuten je Meldung (14 Tage, wie beim Server)
pub const MAX_MIN: u32 = 20_160;
const MAX_SECS: u32 = MAX_MIN * 60;
/// Abstand zwischen zwei Meldungen
pub const INTERVAL_SECS: u64 = 3 * 3600;
/// Wie oft der Hintergrundfaden nachsieht, ob eine Meldung fällig ist
const CHECK: Duration = Duration::from_secs(600);
/// Zeitlimit je Schritt einer Anfrage (Namensauflösung, Verbindung, Senden, Antwort)
const TIMEOUT_MS: i32 = 2000;
/// Nur in Testbauten gesetzt: Port eines Testservers auf diesem Rechner (ohne TLS).
const TEST_PORT: Option<&str> = option_env!("ATM_STATISTIK_TESTPORT");
/// Nur in Testbauten gesetzt: sendet nichts.
const TEST_BUILD: bool = option_env!("ATM_TESTBAU").is_some();

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    id: Option<String>,
    /// gesammelte, noch nicht gemeldete Laufzeit in Sekunden
    secs: u32,
    /// letzte Meldung (Unix-Sekunden)
    last: Option<u64>,
    /// Kennung gesperrt oder früher widersprochen: nichts mehr senden
    aus: bool,
}

static FILE: Mutex<()> = Mutex::new(());
/// Datei vorhanden, aber nicht lesbar oder beschädigt: in diesem Lauf nichts mehr lesen, schreiben oder senden.
static BROKEN: AtomicBool = AtomicBool::new(false);
static SINCE: Mutex<Option<Instant>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("at.foryou.solutions.alltaskmanager").join("statistik.json"))
}

/// Gelesener Stand. Nur eine fehlende Datei gilt als leer; ist sie nicht lesbar oder beschädigt, None
/// (sonst ginge ein gespeichertes `aus` verloren).
fn parse(read: std::io::Result<Vec<u8>>) -> Option<Data> {
    let mut d: Data = match read {
        Ok(b) => serde_json::from_slice(&b).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
        Err(_) => return None,
    };
    if d.id.as_deref().is_some_and(|s| !valid_id(s)) {
        d.id = None;
    }
    Some(d)
}

/// Datei lesen, ändern und nur bei einer Änderung schreiben (unter Sperre). None: ohne Pfad, nicht
/// lesbar (dann bleibt die Datei unberührt und dieser Lauf sendet nichts mehr) oder nicht schreibbar
/// (dann gilt die Änderung als nicht gespeichert).
fn with<R>(f: impl FnOnce(&mut Data) -> R) -> Option<R> {
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if BROKEN.load(Ordering::SeqCst) {
        return None;
    }
    let p = path()?;
    let Some(mut d) = parse(std::fs::read(&p)) else {
        BROKEN.store(true, Ordering::SeqCst);
        return None;
    };
    let before = serde_json::to_vec(&d).ok();
    let r = f(&mut d);
    let after = serde_json::to_vec(&d).ok();
    if after.is_some() && after != before {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("tmp");
        let saved = after.is_some_and(|b| std::fs::write(&tmp, b).is_ok()) && std::fs::rename(&tmp, &p).is_ok();
        if !saved {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
    }
    Some(r)
}

/// Testbau: nichts senden, nichts speichern.
pub fn test_run() -> bool {
    TEST_PORT.is_none() && (cfg!(debug_assertions) || TEST_BUILD)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Kennung aus 16 Zufallsbytes: UUID v4 ohne Bindestriche, Kleinbuchstaben.
pub fn id_from(mut b: [u8; 16]) -> String {
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn valid_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn add_secs(stored: u32, secs: u64) -> u32 {
    (stored as u64).saturating_add(secs).min(MAX_SECS as u64) as u32
}

fn minutes(secs: u32) -> u32 {
    (secs / 60).min(MAX_MIN)
}

/// Nach angenommener Meldung: gemeldete Minuten abziehen, inzwischen gezählte Zeit bleibt.
fn settle(secs_now: u32, sent_min: u32) -> u32 {
    secs_now.saturating_sub(sent_min.saturating_mul(60))
}

pub fn report_body(id: &str, version: &str, minutes: u32) -> String {
    format!(r#"{{"produkt":"atm","installation":"{id}","version":"{version}","laufzeit_min":{}}}"#, minutes.min(MAX_MIN))
}

/// Nur 410 zusammen mit `{"status":"widersprochen"}` zählt als gesperrte Kennung.
pub fn objected(status: u16, body: &str) -> bool {
    status == 410 && body.split_whitespace().collect::<String>().contains(r#""status":"widersprochen""#)
}

/// Wieder melden? Eine zurückgestellte Uhr (`last` in der Zukunft) blockiert nicht.
pub fn due_again(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|t| t > now || now - t >= INTERVAL_SECS)
}

/// Laufzeit seit dem Start bzw. der letzten Meldung in die Datei übernehmen; bei `aus` wird nichts gezählt.
fn bank(d: &mut Data) {
    let Some(el) = SINCE.lock().ok().and_then(|mut g| g.replace(Instant::now())).map(|t| t.elapsed()) else { return };
    if !d.aus {
        d.secs = add_secs(d.secs, el.as_secs());
    }
}

/// Programmstart: ab jetzt zählt die Laufzeit.
pub fn start_clock() {
    if let Ok(mut g) = SINCE.lock() {
        *g = Some(Instant::now());
    }
}

/// Beim Beenden: Laufzeit dieses Laufs festhalten.
pub fn on_exit() {
    if !test_run() {
        let _ = with(bank);
    }
}

/// Hauptfenster offen: Statistik im Hintergrund, einmal je Lauf.
pub fn begin() {
    if test_run() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("statistik".into()).spawn(|| loop {
        run_once();
        std::thread::sleep(CHECK);
    });
}

/// Ein Durchgang: melden, wenn fällig.
fn run_once() {
    let report = with(|d| {
        if d.aus || !due_again(d.last, now_secs()) {
            return None;
        }
        d.last = Some(now_secs());
        bank(d);
        if d.id.is_none() {
            let mut b = [0u8; 16];
            if !random(&mut b) {
                return None;
            }
            d.id = Some(id_from(b));
        }
        Some((d.id.clone()?, minutes(d.secs)))
    })
    .flatten();
    let Some((id, sent)) = report else { return };
    match post("melden", &report_body(&id, env!("CARGO_PKG_VERSION"), sent)) {
        Some((204, _)) => {
            let _ = with(|d| d.secs = settle(d.secs, sent));
        }
        Some((status, body)) if objected(status, &body) => {
            let _ = with(stop);
        }
        _ => {}
    }
}

/// Gesperrte Kennung: nichts mehr senden, Kennung und Zähler löschen.
fn stop(d: &mut Data) {
    *d = Data { aus: true, ..Data::default() };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

type H = *mut std::ffi::c_void;
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(alg: H, buf: *mut u8, len: u32, flags: u32) -> i32;
}
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
    fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(h: H, server: *const u16, port: u16, reserved: u32) -> H;
    fn WinHttpOpenRequest(h: H, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> H;
    fn WinHttpSendRequest(h: H, headers: *const u16, headers_len: u32, optional: *const std::ffi::c_void, optional_len: u32, total_len: u32, ctx: usize) -> i32;
    fn WinHttpReceiveResponse(h: H, reserved: H) -> i32;
    fn WinHttpQueryHeaders(h: H, level: u32, name: *const u16, buf: *mut std::ffi::c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(h: H, buf: *mut std::ffi::c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: H) -> i32;
}

fn random(b: &mut [u8; 16]) -> bool {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 16, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0 }
}

/// POST an `HOST/PATH/<action>` über WinHTTP. Status und Anfang der Antwort; None = keine Verbindung.
fn post(action: &str, body: &str) -> Option<(u16, String)> {
    const ACCESS_AUTOMATIC_PROXY: u32 = 4;
    const FLAG_SECURE: u32 = 0x0080_0000;
    const QUERY_STATUS_NUMBER: u32 = 19 | 0x2000_0000;
    let agent = wide(&format!("Alltaskmanager/{} (+https://{HOST}/)", env!("CARGO_PKG_VERSION")));
    let (host, port, flags) = match TEST_PORT.and_then(|p| p.parse().ok()) {
        Some(port) => ("127.0.0.1", port, 0),
        None => (HOST, 443, FLAG_SECURE),
    };
    let (host, path) = (wide(host), wide(&format!("{PATH}/{action}")));
    let (verb, headers) = (wide("POST"), wide("Content-Type: application/json\r\n"));
    let null = std::ptr::null::<u16>();
    unsafe {
        let session = WinHttpOpen(agent.as_ptr(), ACCESS_AUTOMATIC_PROXY, null, null, 0);
        if session.is_null() {
            return None;
        }
        WinHttpSetTimeouts(session, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let mut status = None;
        let conn = WinHttpConnect(session, host.as_ptr(), port, 0);
        if !conn.is_null() {
            let req = WinHttpOpenRequest(conn, verb.as_ptr(), path.as_ptr(), null, null, std::ptr::null(), flags);
            if !req.is_null() {
                let len = body.len() as u32;
                if WinHttpSendRequest(req, headers.as_ptr(), u32::MAX, body.as_ptr().cast(), len, len, 0) != 0
                    && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0
                {
                    let (mut code, mut size) = (0u32, 4u32);
                    if WinHttpQueryHeaders(req, QUERY_STATUS_NUMBER, null, (&mut code as *mut u32).cast(), &mut size, std::ptr::null_mut()) != 0 {
                        // Die Antwort, die zählt, ist kurz; mehr wird nicht gelesen.
                        let (mut buf, mut got, mut n) = ([0u8; 256], 0usize, 0u32);
                        while got < buf.len() && WinHttpReadData(req, buf[got..].as_mut_ptr().cast(), (buf.len() - got) as u32, &mut n) != 0 && n > 0 {
                            got += n as usize;
                        }
                        status = Some((code as u16, String::from_utf8_lossy(&buf[..got]).into_owned()));
                    }
                }
                WinHttpCloseHandle(req);
            }
            WinHttpCloseHandle(conn);
        }
        WinHttpCloseHandle(session);
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_uuid_v4() {
        let id = id_from([0xff; 16]);
        assert!(valid_id(&id));
        assert_eq!(&id[12..13], "4");
        assert_eq!(&id[16..17], "b");
        assert!(!valid_id("ABCDEF0123456789abcdef0123456789"));
        assert!(!valid_id("abc"));
    }

    #[test]
    fn runtime_counts_and_caps() {
        assert_eq!(add_secs(0, 125), 125);
        assert_eq!(minutes(125), 2);
        assert_eq!(add_secs(MAX_SECS - 5, 1000), MAX_SECS);
        assert_eq!(minutes(MAX_SECS), MAX_MIN);
        assert_eq!(settle(200, 2), 80);
        assert_eq!(settle(50, 2), 0);
    }

    #[test]
    fn bodies() {
        assert_eq!(report_body("ab", "1.0.2", 99_999), r#"{"produkt":"atm","installation":"ab","version":"1.0.2","laufzeit_min":20160}"#);
    }

    #[test]
    fn objection_needs_status_and_body() {
        assert!(objected(410, r#"{"status":"widersprochen"}"#));
        assert!(objected(410, "{ \"status\": \"widersprochen\" }\n"));
        assert!(!objected(410, "<html>Gone</html>"));
        assert!(!objected(200, r#"{"status":"widersprochen"}"#));
    }

    #[test]
    fn interval() {
        assert!(due_again(None, 100));
        assert!(!due_again(Some(1000), 1000 + INTERVAL_SECS - 1));
        assert!(due_again(Some(1000), 1000 + INTERVAL_SECS));
        assert!(due_again(Some(5000), 1000));
    }

    #[test]
    fn only_missing_file_counts_as_empty() {
        use std::io::{Error, ErrorKind};
        assert!(parse(Err(Error::from(ErrorKind::NotFound))).is_some_and(|d| !d.aus));
        assert!(parse(Err(Error::from(ErrorKind::PermissionDenied))).is_none());
        assert!(parse(Ok(br#"{"aus":tr"#.to_vec())).is_none());
        assert!(parse(Ok(br#"{"aus":true}"#.to_vec())).is_some_and(|d| d.aus));
        assert!(parse(Ok(br#"{"id":"kaputt"}"#.to_vec())).is_some_and(|d| d.id.is_none()));
    }

    #[test]
    fn stop_clears_id_and_counter() {
        let mut d = Data { id: Some("a".repeat(32)), secs: 99, last: Some(1), aus: false };
        stop(&mut d);
        assert!(d.aus && d.id.is_none() && d.secs == 0 && d.last.is_none());
    }
}
