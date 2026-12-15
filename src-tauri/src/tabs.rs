//! Tab-Liste ohne Eingriff in den Browser: Titel über UI Automation (Tab-Leiste der
//! Browserfenster), Domain bei Firefox aus der Sitzungsdatei des Profils (nur gelesen).
//! Adressen bleiben im Arbeitsspeicher; an die Oberfläche geht nur die Domain.
//! Last je Tab (Firefox): about:processes wird auf Knopfdruck kurz geöffnet, gelesen und
//! wieder geschlossen; danach ist der vorher aktive Tab wieder aktiv.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};
use windows::core::{Interface, BOOL, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Serialize, Clone)]
pub struct Tab {
    pub browser: &'static str,
    pub pid: u32,
    pub hwnd: isize,
    /// Fensternummer, bleibt stehen, solange das Fenster offen ist
    pub win: u32,
    /// Position in der Tab-Leiste des Fensters (0-basiert)
    pub idx: u32,
    pub title: String,
    pub domain: String,
    /// Aktiver Tab seines Fensters
    pub active: bool,
}

/// Ein Firefox-Inhaltsprozess laut about:processes mit seinen Tabs.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Load {
    pub pid: u32,
    pub origin: String,
    pub mem_mb: f64,
    pub cpu: f32,
    pub tabs: Vec<String>,
}

const FIREFOX_CLASS: &str = "MozillaWindowClass";

struct Win {
    hwnd: HWND,
    pid: u32,
    firefox: bool,
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let out = &mut *(lp.0 as *mut Vec<Win>);
    if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 && GetWindow(hwnd, GW_OWNER).is_err() {
        let c = class_of(hwnd);
        if c == FIREFOX_CLASS || c == "Chrome_WidgetWin_1" {
            out.push(Win { hwnd, pid: pid_of(hwnd), firefox: c == FIREFOX_CLASS });
        }
    }
    BOOL(1)
}

/// Sichtbare Hauptfenster von Firefox und Chromium-Browsern (Z-Reihenfolge).
fn browser_windows() -> Vec<Win> {
    let mut v = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

struct Item {
    el: IUIAutomationElement,
    title: String,
    active: bool,
}

enum Strip {
    Found(IUIAutomationElement),
    /// Fenster ohne Tab-Leiste (App-, Popup-, DevTools-Fenster): erst später wieder suchen
    Missing(Instant),
}

/// UI Automation läuft in einem eigenen, dauerhaften Thread. Er merkt sich die Tab-Leiste
/// je Fenster; deren Suche ist der teure Teil (rund 50 ms je Fenster).
struct Worker {
    ua: IUIAutomation,
    c_strip: IUIAutomationCondition,
    c_ff_strip: IUIAutomationCondition,
    c_item: IUIAutomationCondition,
    c_button: IUIAutomationCondition,
    c_doc: IUIAutomationCondition,
    req: IUIAutomationCacheRequest,
    strips: HashMap<isize, Strip>,
    /// HWND -> feste Fensternummer (Reihenfolge des ersten Auftretens)
    order: HashMap<isize, u32>,
    next_win: u32,
    /// Firefox-Sitzungsdatei: Pfad, Änderungszeit, Titel -> Domain
    ff: Option<(PathBuf, SystemTime, HashMap<String, String>)>,
}

enum Job {
    List(HashMap<u32, &'static str>, Sender<Vec<Tab>>),
    Activate(isize, u32, u32, String, Sender<Result<(), String>>),
    Firefox(PathBuf, Sender<Result<Vec<Load>, String>>),
}

static JOBS: OnceLock<Sender<Job>> = OnceLock::new();

fn send(job: Job) {
    let tx = JOBS.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::spawn(move || run(rx));
        tx
    });
    let _ = tx.send(job);
}

fn prop(ua: &IUIAutomation, id: UIA_PROPERTY_ID, v: windows::Win32::System::Variant::VARIANT) -> windows::core::Result<IUIAutomationCondition> {
    unsafe { ua.CreatePropertyCondition(id, &v) }
}

fn new_worker() -> windows::core::Result<Worker> {
    unsafe {
        let ua2: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        // Ein hängendes Browserfenster darf den Thread nicht lange blockieren
        let _ = ua2.SetConnectionTimeout(3000);
        let _ = ua2.SetTransactionTimeout(10000);
        let ua: IUIAutomation = ua2.cast()?;
        let ct = |t: UIA_CONTROLTYPE_ID| prop(&ua, UIA_ControlTypePropertyId, t.0.into());
        let c_strip = ct(UIA_TabControlTypeId)?;
        let c_ff_strip = ua.CreateAndCondition(&c_strip, &prop(&ua, UIA_AutomationIdPropertyId, BSTR::from("tabbrowser-tabs").into())?)?;
        let req = ua.CreateCacheRequest()?;
        req.AddProperty(UIA_NamePropertyId)?;
        req.AddProperty(UIA_SelectionItemIsSelectedPropertyId)?;
        Ok(Worker {
            c_item: ct(UIA_TabItemControlTypeId)?,
            c_button: ct(UIA_ButtonControlTypeId)?,
            c_doc: ct(UIA_DocumentControlTypeId)?,
            c_strip,
            c_ff_strip,
            req,
            ua,
            strips: HashMap::new(),
            order: HashMap::new(),
            next_win: 1,
            ff: None,
        })
    }
}

fn run(rx: Receiver<Job>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut w = new_worker();
    for job in rx {
        let Ok(w) = w.as_mut() else {
            // Ohne UI Automation: leere Antworten bzw. Fehler, die Oberfläche zeigt den Hinweis
            match job {
                Job::List(_, tx) => drop(tx.send(Vec::new())),
                Job::Activate(.., tx) => drop(tx.send(Err("uia".into()))),
                Job::Firefox(_, tx) => drop(tx.send(Err("uia".into()))),
            }
            continue;
        };
        match job {
            Job::List(map, tx) => drop(tx.send(w.list(&map))),
            Job::Activate(h, pid, idx, title, tx) => drop(tx.send(w.activate(HWND(h as *mut _), pid, idx, &title))),
            Job::Firefox(exe, tx) => drop(tx.send(w.firefox_load(&exe))),
        }
    }
}

impl Worker {
    /// Liegt das Element im Webinhalt (unter einem Document)? Dann ist es keine Browser-Tab-Leiste.
    fn in_document(&self, e: &IUIAutomationElement) -> bool {
        unsafe {
            let Ok(walker) = self.ua.ControlViewWalker() else { return false };
            let mut cur = walker.GetParentElement(e).ok();
            for _ in 0..12 {
                let Some(p) = cur else { break };
                if p.CurrentControlType().is_ok_and(|t| t == UIA_DocumentControlTypeId) {
                    return true;
                }
                cur = walker.GetParentElement(&p).ok();
            }
            false
        }
    }

    fn find_strip(&self, hwnd: HWND, firefox: bool) -> Option<IUIAutomationElement> {
        unsafe {
            let root = self.ua.ElementFromHandle(hwnd).ok()?;
            let s = root.FindFirst(TreeScope_Descendants, if firefox { &self.c_ff_strip } else { &self.c_strip }).ok()?;
            (firefox || !self.in_document(&s)).then_some(s)
        }
    }

    /// Tab-Elemente eines Fensters in Reihenfolge. Gesucht wird nur in der Tab-Leiste
    /// (Firefox: „tabbrowser-tabs“, Chromium: erste Tab-Leiste außerhalb des Webinhalts).
    /// Name und Auswahl kommen in einem Aufruf aus dem Cache.
    fn items(&mut self, hwnd: HWND, firefox: bool) -> Vec<Item> {
        let key = hwnd.0 as isize;
        for fresh in [false, true] {
            let stale = match self.strips.get(&key) {
                None => true,
                Some(Strip::Missing(t)) => t.elapsed() > Duration::from_secs(30),
                Some(Strip::Found(_)) => fresh,
            };
            if stale {
                let s = self.find_strip(hwnd, firefox).map_or(Strip::Missing(Instant::now()), Strip::Found);
                self.strips.insert(key, s);
            }
            let Some(Strip::Found(strip)) = self.strips.get(&key) else { return Vec::new() };
            if let Ok(arr) = unsafe { strip.FindAllBuildCache(TreeScope_Descendants, &self.c_item, &self.req) } {
                return (0..unsafe { arr.Length() }.unwrap_or(0))
                    .filter_map(|i| unsafe { arr.GetElement(i) }.ok())
                    .map(|el| unsafe {
                        let title = el.CachedName().map(|b| b.to_string()).unwrap_or_default();
                        let active = el
                            .GetCachedPropertyValue(UIA_SelectionItemIsSelectedPropertyId)
                            .ok()
                            .and_then(|v| bool::try_from(&v).ok())
                            .unwrap_or(false);
                        Item { el, title, active }
                    })
                    .collect();
            }
            // Gemerkte Leiste ungültig (Fenster neu aufgebaut): einmal neu suchen
            if fresh {
                break;
            }
        }
        Vec::new()
    }

    fn list(&mut self, browser_of: &HashMap<u32, &'static str>) -> Vec<Tab> {
        let wins = browser_windows();
        let alive = |h: &isize| wins.iter().any(|w| w.hwnd.0 as isize == *h);
        self.strips.retain(|h, _| alive(h));
        self.order.retain(|h, _| alive(h));
        let domains = if wins.iter().any(|w| w.firefox) { self.take_domains() } else { HashMap::new() };
        let mut out = Vec::new();
        for w in &wins {
            let Some(&browser) = browser_of.get(&w.pid) else { continue };
            let items = self.items(w.hwnd, w.firefox);
            if items.is_empty() {
                continue;
            }
            let h = w.hwnd.0 as isize;
            let win = *self.order.entry(h).or_insert_with(|| {
                self.next_win += 1;
                self.next_win - 1
            });
            for (i, Item { title, active, .. }) in items.into_iter().enumerate() {
                let domain = if w.firefox { domains.get(&title).cloned().unwrap_or_default() } else { String::new() };
                out.push(Tab { browser, pid: w.pid, hwnd: h, win, idx: i as u32, active, title, domain });
            }
        }
        if let Some(ff) = self.ff.as_mut() {
            ff.2 = domains;
        }
        out.sort_by_key(|t| (t.win, t.idx));
        out
    }

    /// Holt das Fenster nach vorn und aktiviert den Tab. PID und Titel sichern ab, dass es
    /// noch dasselbe Fenster ist und sich die Tab-Leiste nicht verschoben hat.
    fn activate(&mut self, hwnd: HWND, pid: u32, idx: u32, title: &str) -> Result<(), String> {
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || pid_of(hwnd) != pid {
                return Err("gone".into());
            }
        }
        let items = self.items(hwnd, class_of(hwnd) == FIREFOX_CLASS);
        let e = items
            .iter()
            .enumerate()
            .filter(|(_, e)| e.title == title)
            .min_by_key(|(i, _)| i.abs_diff(idx as usize))
            .map(|(_, e)| e)
            .ok_or("gone")?;
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
            let p: IUIAutomationSelectionItemPattern = e.el.GetCurrentPatternAs(UIA_SelectionItemPatternId).map_err(|_| "select")?;
            p.Select().map_err(|_| "select".to_string())
        }
    }

    /// Je Firefox-Fenster: aktiver Tab und alle Tab-Titel.
    fn ff_state(&mut self) -> HashMap<isize, (Option<String>, Vec<String>)> {
        browser_windows()
            .into_iter()
            .filter(|w| w.firefox)
            .map(|w| {
                let items = self.items(w.hwnd, true);
                let act = items.iter().find(|i| i.active).map(|i| i.title.clone());
                (w.hwnd.0 as isize, (act, items.into_iter().map(|i| i.title).collect()))
            })
            .collect()
    }

    /// Tabs, die gegenüber `before` neu sind (neues Fenster oder Titel, die es vorher nicht gab).
    fn new_tabs(&mut self, before: &HashMap<isize, (Option<String>, Vec<String>)>) -> Vec<(isize, Item)> {
        let mut out = Vec::new();
        for w in browser_windows().into_iter().filter(|w| w.firefox) {
            let h = w.hwnd.0 as isize;
            let mut old: Vec<&String> = before.get(&h).map(|b| b.1.iter().collect()).unwrap_or_default();
            for it in self.items(w.hwnd, true) {
                if let Some(p) = old.iter().position(|t| **t == it.title) {
                    old.swap_remove(p);
                } else {
                    out.push((h, it));
                }
            }
        }
        out
    }

    fn close_tab(&self, it: &Item) {
        unsafe {
            let _ = it
                .el
                .FindFirst(TreeScope_Descendants, &self.c_button)
                .and_then(|b| b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId))
                .and_then(|p| p.Invoke());
        }
    }

    /// Öffnet about:processes in Firefox (Befehlszeile, wie ein Link von außen), liest die Tabelle
    /// per UI Automation, schließt den Tab und stellt den vorher aktiven Tab und das vorher
    /// vorne liegende Fenster wieder her. Keine Einstellung wird geändert. Geschlossen werden
    /// nur Tabs, die es vorher nicht gab und die die Prozessverwaltung zeigen.
    fn firefox_load(&mut self, exe: &Path) -> Result<Vec<Load>, String> {
        let fg = unsafe { GetForegroundWindow() };
        let before = self.ff_state();
        if before.is_empty() {
            return Err("nowindow".into());
        }
        std::process::Command::new(exe).args(["-new-tab", "about:processes"]).spawn().map_err(|_| "start")?;
        // Warten auf einen neuen Tab, dessen Dokument about:processes ist
        let mut found = None;
        'wait: for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(200));
            for (h, it) in self.new_tabs(&before) {
                if let Some(doc) = self.pm_doc(HWND(h as *mut _), &it.title) {
                    found = Some((it.title, doc));
                    break 'wait;
                }
            }
        }
        let mut cells = None;
        if let Some((_, doc)) = &found {
            // about:processes misst über Intervalle: kurz warten, damit die CPU-Werte stehen
            std::thread::sleep(Duration::from_millis(2200));
            for _ in 0..3 {
                cells = self.doc_cells(doc).filter(|c| c.iter().any(|x| proc_head(x).is_some()));
                if cells.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        // Aufräumen immer, auch nach Fehlern: nur neue Tabs, deren Dokument about:processes ist.
        // Der Titel kann sich seit dem Fund geändert haben (Ladezustand): beide Titel gelten.
        let mut titles: Vec<String> = Vec::new();
        if let Some((t, doc)) = &found {
            titles.push(t.clone());
            if let Ok(n) = unsafe { doc.CurrentName() } {
                titles.push(n.to_string());
            }
        }
        self.cleanup_pm(&before, &titles);
        let title = found.map(|f| f.0);
        unsafe {
            let _ = SetForegroundWindow(fg);
        }
        match (title, cells) {
            (None, _) => Err("timeout".into()),
            (_, None) => Err("read".into()),
            (_, Some(c)) => Ok(parse_processes(&c)),
        }
    }

    /// Schließt neue about:processes-Tabs und wählt vorher den damals aktiven Tab des Fensters.
    fn cleanup_pm(&mut self, before: &HashMap<isize, (Option<String>, Vec<String>)>, titles: &[String]) {
        let fresh: Vec<(isize, Item)> = self
            .new_tabs(before)
            .into_iter()
            // Titel bekannt: schon beim Warten als about:processes geprüft; sonst jetzt prüfen
            .filter(|(h, it)| titles.contains(&it.title) || self.pm_doc(HWND(*h as *mut _), &it.title).is_some())
            .collect();
        for (wh, _) in &fresh {
            if let Some(prev) = before.get(wh).and_then(|b| b.0.clone()) {
                if let Some(p) = self.items(HWND(*wh as *mut _), true).into_iter().find(|i| i.title == prev) {
                    unsafe {
                        let _ = p.el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|s| s.Select());
                    }
                }
            }
        }
        for (_, it) in &fresh {
            self.close_tab(it);
        }
    }

    /// Dokument mit diesem Titel im Fenster, nur wenn seine Adresse about:processes ist.
    fn pm_doc(&self, hwnd: HWND, title: &str) -> Option<IUIAutomationElement> {
        unsafe {
            let root = self.ua.ElementFromHandle(hwnd).ok()?;
            let named = prop(&self.ua, UIA_NamePropertyId, BSTR::from(title).into()).ok()?;
            let doc = root.FindFirst(TreeScope_Descendants, &self.ua.CreateAndCondition(&self.c_doc, &named).ok()?).ok()?;
            let url = doc.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()).ok().map(|b| b.to_string());
            url.is_some_and(|u| u.starts_with("about:processes")).then_some(doc)
        }
    }

    /// Namen aller Tabellenzellen (DataItem) im Dokument, in einem Aufruf.
    fn doc_cells(&self, doc: &IUIAutomationElement) -> Option<Vec<String>> {
        unsafe {
            let c_cell = prop(&self.ua, UIA_ControlTypePropertyId, UIA_DataItemControlTypeId.0.into()).ok()?;
            let arr = doc.FindAllBuildCache(TreeScope_Descendants, &c_cell, &self.req).ok()?;
            Some((0..arr.Length().unwrap_or(0)).filter_map(|i| arr.GetElement(i).ok()).map(|e| e.CachedName().map(|b| b.to_string()).unwrap_or_default()).collect())
        }
    }

    /// Titel -> Domain aus der Sitzungsdatei; neu gelesen nur, wenn sich die Datei geändert hat.
    fn take_domains(&mut self) -> HashMap<String, String> {
        let Some((path, mtime)) = recovery_file() else { return HashMap::new() };
        if let Some((p, m, map)) = self.ff.as_mut() {
            if *p == path && *m == mtime {
                return std::mem::take(map);
            }
        }
        let map = std::fs::read(&path).ok().and_then(|b| parse_session(&b)).unwrap_or_default();
        self.ff = Some((path, mtime, HashMap::new()));
        map
    }
}

/// Alle Tabs aller Browserfenster. `browser_of` ordnet die PID des Fensters einem Browser zu.
pub fn list(browser_of: HashMap<u32, &'static str>) -> Vec<Tab> {
    let (tx, rx) = channel();
    send(Job::List(browser_of, tx));
    rx.recv().unwrap_or_default()
}

pub fn activate(hwnd: isize, pid: u32, idx: u32, title: String) -> Result<(), String> {
    let (tx, rx) = channel();
    send(Job::Activate(hwnd, pid, idx, title, tx));
    rx.recv().unwrap_or_else(|_| Err("uia".into()))
}

/// Last je Firefox-Inhaltsprozess (öffnet kurz about:processes, siehe `Worker::firefox_load`).
pub fn firefox_load(exe: PathBuf) -> Result<Vec<Load>, String> {
    let (tx, rx) = channel();
    send(Job::Firefox(exe, tx));
    rx.recv().unwrap_or_else(|_| Err("uia".into()))
}

// --- about:processes ---

/// Zellen von about:processes: „Herkunft (PID) …“, Speicher, CPU, danach „Tab: Titel“-Zeilen.
fn parse_processes(cells: &[String]) -> Vec<Load> {
    let mut out: Vec<Load> = Vec::new();
    let mut i = 0;
    while i < cells.len() {
        let c = &cells[i];
        if let Some(t) = c.strip_prefix("Tab: ") {
            if let Some(l) = out.last_mut() {
                l.tabs.push(t.to_string());
            }
        } else if let Some((origin, pid)) = proc_head(c) {
            if let (Some(mem_mb), Some(cpu)) = (cells.get(i + 1).and_then(|s| parse_mem(s)), cells.get(i + 2).map(|s| parse_cpu(s))) {
                out.push(Load { pid, origin, mem_mb, cpu, tabs: Vec::new() });
                i += 3;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// „http://192.0.2.10 (45708) Alle Threads …“ -> ("http://192.0.2.10", 45708)
fn proc_head(c: &str) -> Option<(String, u32)> {
    let open = c.find(" (")?;
    let rest = &c[open + 2..];
    let pid = rest[..rest.find(')')?].parse().ok()?;
    Some((c[..open].to_string(), pid))
}

fn num(s: &str) -> Option<f64> {
    s.trim().replace(['\u{a0}', '\u{202f}'], "").replace(',', ".").parse().ok()
}

fn parse_mem(s: &str) -> Option<f64> {
    let (n, unit) = s.trim().rsplit_once(|c: char| c.is_whitespace())?;
    let f = match unit {
        "B" => 1.0 / 1_048_576.0,
        "KB" | "kB" => 1.0 / 1024.0,
        "MB" => 1.0,
        "GB" => 1024.0,
        "TB" => 1_048_576.0,
        _ => return None,
    };
    Some(num(n)? * f)
}

/// „0,0046 %“, „82 %“ oder Text wie „untätig“/„idle“ (= 0)
fn parse_cpu(s: &str) -> f32 {
    s.trim().strip_suffix('%').and_then(num).unwrap_or(0.0) as f32
}

// --- Firefox-Sitzungsdatei (mozLz4) ---

/// Neueste recovery.jsonlz4 aller Firefox-Profile (das laufende Profil schreibt sie laufend).
fn recovery_file() -> Option<(PathBuf, SystemTime)> {
    let base = PathBuf::from(std::env::var_os("APPDATA")?).join("Mozilla\\Firefox\\Profiles");
    std::fs::read_dir(base)
        .ok()?
        .flatten()
        .filter_map(|d| {
            let p = d.path().join("sessionstore-backups\\recovery.jsonlz4");
            let m = std::fs::metadata(&p).ok()?.modified().ok()?;
            Some((p, m))
        })
        .max_by_key(|(_, m)| *m)
}

#[derive(Deserialize)]
struct Sess<'a> {
    #[serde(borrow, default)]
    windows: Vec<SWin<'a>>,
}
#[derive(Deserialize)]
struct SWin<'a> {
    #[serde(borrow, default)]
    tabs: Vec<STab<'a>>,
}
#[derive(Deserialize)]
struct STab<'a> {
    #[serde(default)]
    index: Option<u64>,
    #[serde(borrow, default)]
    entries: Vec<SEntry<'a>>,
}
#[derive(Deserialize)]
struct SEntry<'a> {
    #[serde(borrow, default)]
    url: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    title: Option<Cow<'a, str>>,
}

fn parse_session(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let body = bytes.strip_prefix(b"mozLz40\0")?;
    let size = u32::from_le_bytes(body.get(..4)?.try_into().ok()?) as usize;
    if size > 256 << 20 {
        return None;
    }
    let json = lz4_flex::block::decompress(&body[4..], size).ok()?;
    let s: Sess = serde_json::from_slice(&json).ok()?;
    let mut map = HashMap::new();
    for t in s.windows.iter().flat_map(|w| &w.tabs) {
        let i = t.index.unwrap_or(1).max(1) as usize - 1;
        let Some(e) = t.entries.get(i).or(t.entries.last()) else { continue };
        let Some(url) = e.url.as_deref() else { continue };
        let title = e.title.as_deref().filter(|x| !x.is_empty()).unwrap_or(url);
        map.entry(title.to_string()).or_insert_with(|| domain_of(url));
    }
    Some(map)
}

/// Nur der Hostname (ohne „www.“); about:-Seiten und Ähnliches unverändert ohne Pfad.
pub fn domain_of(url: &str) -> String {
    match url.split_once("://") {
        Some((_, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let host = host.rsplit('@').next().unwrap_or(host);
            host.strip_prefix("www.").unwrap_or(host).to_string()
        }
        None => url.split(['?', '#']).next().unwrap_or_default().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn browser_map() -> HashMap<u32, &'static str> {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        sys.processes()
            .iter()
            .filter_map(|(p, x)| crate::browsers::id_of(&x.name().to_string_lossy().to_lowercase()).map(|id| (p.as_u32(), id)))
            .collect()
    }
    /// Messlauf am echten System (nur lesend): `cargo test live_tabs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_tabs() {
        let map = browser_map();
        let t0 = Instant::now();
        let tabs = list(map.clone());
        let with_dom = tabs.iter().filter(|t| !t.domain.is_empty()).count();
        println!("Tabs: {}, mit Domain: {}, aktiv: {}, Dauer: {} ms", tabs.len(), with_dom, tabs.iter().filter(|t| t.active).count(), t0.elapsed().as_millis());
        let mut per: HashMap<&str, usize> = HashMap::new();
        tabs.iter().for_each(|t| *per.entry(t.browser).or_default() += 1);
        println!("Je Browser: {per:?}");
        let t1 = Instant::now();
        let _ = list(map);
        println!("Zweiter Lauf: {} ms", t1.elapsed().as_millis());
    }
    /// Öffnet kurz about:processes: `cargo test live_firefox_load -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_firefox_load() {
        let before: Vec<(isize, String)> = list(browser_map()).into_iter().filter(|t| t.active && t.browser == "firefox").map(|t| (t.hwnd, t.title)).collect();
        let t0 = Instant::now();
        let mut l = firefox_load(crate::browsers::exe_path("firefox").unwrap()).unwrap();
        println!("Prozesse: {}, Tabs: {}, Dauer: {} ms", l.len(), l.iter().map(|x| x.tabs.len()).sum::<usize>(), t0.elapsed().as_millis());
        l.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        for x in l.iter().take(3) {
            println!("PID {} CPU {:.1} % RAM {:.0} MB Tabs {}", x.pid, x.cpu, x.mem_mb, x.tabs.len());
        }
        std::thread::sleep(Duration::from_millis(800));
        let after: Vec<(isize, String)> = list(browser_map()).into_iter().filter(|t| t.active && t.browser == "firefox").map(|t| (t.hwnd, t.title)).collect();
        let diff: Vec<_> = after.iter().filter(|x| !before.contains(x)).collect();
        println!("Aktive Tabs wie vorher: {} (vorher {}, nachher {}), abweichend: {:?}", diff.is_empty(), before.len(), after.len(), diff);
        for d in &diff {
            println!("  vorher in diesem Fenster: {:?}", before.iter().find(|b| b.0 == d.0));
        }
        for b in before.iter().filter(|b| !after.iter().any(|a| a.0 == b.0)) {
            let alive = unsafe { IsWindow(Some(HWND(b.0 as *mut _))).as_bool() };
            println!("  FEHLT nachher: {} (Fenster existiert: {alive}) {}", b.0, b.1);
        }
    }
    #[test]
    fn processes_table() {
        let cells: Vec<String> = [
            "Name", "Speicher", "CPU", "⚙",
            "Firefox (36308) Alle Threads dieses Prozesses für 5 Sekunden mit Profiler analysieren", "4 GB", "82 %",
            "http://192.0.2.10 (45708) Alle Threads …", "31 MB", "untätig", "Tabs entladen und Prozess beenden",
            "Tab: Entwurf A", "Tab schließen", "Tab: Entwurf B", "Tab schließen",
            "https://x.at (80724) x", "1,5 GB", "0,0046 %", "Tab: X",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let l = parse_processes(&cells);
        assert_eq!(l.len(), 3);
        assert_eq!((l[0].pid, l[0].mem_mb, l[0].cpu), (36308, 4096.0, 82.0));
        assert_eq!((l[1].pid, l[1].cpu, l[1].tabs.clone()), (45708, 0.0, vec!["Entwurf A".to_string(), "Entwurf B".to_string()]));
        assert_eq!((l[2].origin.as_str(), l[2].mem_mb, l[2].tabs.len()), ("https://x.at", 1536.0, 1));
    }
    #[test]
    fn domains() {
        assert_eq!(domain_of("https://www.example.com/a?b"), "example.com");
        assert_eq!(domain_of("https://sub.example.org:8080/x"), "sub.example.org:8080");
        assert_eq!(domain_of(&format!("https://u{}h.example.org/x", '@')), "h.example.org");
        assert_eq!(domain_of("about:processes"), "about:processes");
        assert_eq!(domain_of("about:reader?url=x"), "about:reader");
    }
    #[test]
    fn session_roundtrip() {
        let json = br#"{"windows":[{"tabs":[{"index":2,"entries":[{"url":"https://a.at/","title":"A"},{"url":"https://www.b.de/x","title":"B \"x\""}]}]}],"other":[1,2]}"#;
        let mut f = b"mozLz40\0".to_vec();
        f.extend_from_slice(&(json.len() as u32).to_le_bytes());
        f.extend_from_slice(&lz4_flex::block::compress(json));
        let m = parse_session(&f).unwrap();
        assert_eq!(m.get("B \"x\"").map(String::as_str), Some("b.de"));
        assert!(!m.contains_key("A"));
    }
}
