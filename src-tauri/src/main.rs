#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Alltaskmanager: Prozesse und Tabs bleiben lokal; ins Netz geht nur die Nutzungsstatistik (usage.rs).

mod browsers;
mod tabs;
mod usage;
mod winapi;

use serde::Serialize;
use tauri::Manager;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;
use sysinfo::{Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Systemprozesse, die der Alltaskmanager nie beendet.
const PROTECTED: &[&str] = &[
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
    "services.exe", "lsass.exe", "lsm.exe", "dwm.exe", "memory compression", "fontdrvhost.exe",
    "svchost.exe", "wudfhost.exe", "securityhealthservice.exe",
];

fn is_protected(pid: u32, lname: &str) -> bool {
    pid <= 4 || PROTECTED.contains(&lname)
}

/// Ein Elternprozess zählt nur, wenn er nicht jünger als das Kind ist (sonst wiederverwendete PID).
fn parent_ok(parent_start: u64, child_start: u64) -> bool {
    parent_start <= child_start
}

struct State {
    sys: System,
    nets: Networks,
    last: Instant,
    own_pid: u32,
    installed: Vec<browsers::Browser>,
    services: HashMap<u32, Vec<String>>,
    tick: u32,
}

#[derive(Serialize)]
struct Proc {
    pid: u32,
    name: String,
    /// Schlüssel für die Typ-Spalte (type-*)
    ty: &'static str,
    raw: String,
    cpu: f32,
    mem_mb: f64,
    disk_kb: f64,
    group: &'static str,
    start: u64,
    /// Dienste im Prozess (svchost) bzw. Typ-Rohwert
    sub: Vec<String>,
    /// Fenstertitel (bei Browser-Hauptprozessen: aktiver Tab)
    title: Option<String>,
    parent: Option<u32>,
    prot: bool,
    foreign: bool,
}

#[derive(Serialize)]
struct BrowserInfo {
    id: &'static str,
    name: &'static str,
    running: bool,
}

#[derive(Serialize)]
struct Snapshot {
    procs: Vec<Proc>,
    browsers: Vec<BrowserInfo>,
    cpu: f32,
    mem_used_mb: f64,
    mem_total_mb: f64,
    net_kb: f64,
}

fn lower_name(p: &sysinfo::Process) -> String {
    p.name().to_string_lossy().to_lowercase()
}

#[tauri::command]
fn snapshot(state: tauri::State<Mutex<State>>) -> Snapshot {
    let mut st = state.lock().unwrap();
    let secs = st.last.elapsed().as_secs_f64().max(0.2);
    st.last = Instant::now();
    st.sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_user(UpdateKind::OnlyIfNotSet),
    );
    st.sys.refresh_memory();
    if st.tick % 5 == 0 {
        st.services = winapi::services();
    }
    st.tick = st.tick.wrapping_add(1);
    let titles = winapi::window_titles();
    st.sys.refresh_cpu_usage();
    st.nets.refresh(true);
    let net: u64 = st.nets.iter().map(|(_, n)| n.received() + n.transmitted()).sum();
    let cores = st.sys.cpus().len().max(1) as f32;
    let own_user = st.sys.process(Pid::from_u32(st.own_pid)).and_then(|p| p.user_id().cloned());

    let mut running: HashSet<&'static str> = HashSet::new();
    let mut procs = Vec::with_capacity(st.sys.processes().len());
    for (pid, p) in st.sys.processes() {
        let pid = pid.as_u32();
        let lname = lower_name(p);
        // Elternprozess nur, wenn er älter ist als das Kind (sonst wiederverwendete PID)
        let parent = p.parent().filter(|pp| st.sys.process(*pp).is_some_and(|o| parent_ok(o.start_time(), p.start_time()))).map(|x| x.as_u32());
        let cls = if browsers::is_browser_name(&lname) {
            let cmd: Vec<String> = p.cmd().iter().map(|s| s.to_string_lossy().into_owned()).collect();
            browsers::classify(&lname, &cmd)
        } else {
            browsers::classify(&lname, &[])
        };
        let (ty, raw, group, display) = match cls {
            browsers::Class::Browser { id, name, ty, raw } => {
                running.insert(id);
                let disp = if ty == "type-main" { name.to_string() } else { p.name().to_string_lossy().into_owned() };
                (ty, raw, id, disp)
            }
            browsers::Class::WebView => {
                // Eigentümer-App: Vorfahren überspringen, die selbst msedgewebview2.exe sind
                let mut cur = parent;
                let mut owner = String::new();
                for _ in 0..8 {
                    let Some(o) = cur.and_then(|x| st.sys.process(Pid::from_u32(x))) else { break };
                    if lower_name(o) != "msedgewebview2.exe" {
                        owner = o.name().to_string_lossy().into_owned();
                        break;
                    }
                    cur = o.parent().map(|x| x.as_u32());
                }
                ("type-utility", String::new(), "webview", format!("{} ({})", p.name().to_string_lossy(), owner))
            }
            browsers::Class::Other => {
                let is_sys = PROTECTED.contains(&lname.as_str());
                let ty = if pid == st.own_pid { "type-self" } else if is_sys { "type-system" } else { "type-app" };
                (ty, String::new(), if is_sys { "system" } else { "apps" }, p.name().to_string_lossy().into_owned())
            }
        };
        let d = p.disk_usage();
        let foreign = match (&own_user, p.user_id()) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };
        let sub = st.services.get(&pid).cloned().unwrap_or_default();
        let title = if ty == "type-main" { titles.get(&pid).cloned() } else { None };
        procs.push(Proc {
            pid,
            name: display,
            ty,
            raw,
            cpu: p.cpu_usage() / cores,
            mem_mb: p.memory() as f64 / 1_048_576.0,
            disk_kb: (d.read_bytes + d.written_bytes) as f64 / 1024.0 / secs,
            group,
            sub,
            title,
            start: p.start_time(),
            parent,
            prot: is_protected(pid, &lname),
            foreign,
        });
    }
    let browsers = st
        .installed
        .iter()
        .map(|b| BrowserInfo { id: b.id, name: b.name, running: running.contains(b.id) })
        .collect();
    Snapshot {
        procs,
        browsers,
        cpu: st.sys.global_cpu_usage(),
        mem_used_mb: st.sys.used_memory() as f64 / 1_048_576.0,
        mem_total_mb: st.sys.total_memory() as f64 / 1_048_576.0,
        net_kb: net as f64 / 1024.0 / secs,
    }
}

/// Beendet einen Prozess (optional samt Kindprozessen). Schutzregeln gelten auch hier,
/// unabhängig von der Oberfläche. `start` schützt vor wiederverwendeten PIDs.
#[tauri::command]
fn end_process(pid: u32, start: u64, tree: bool, state: tauri::State<Mutex<State>>) -> Result<(u32, u32), String> {
    let st = state.lock().unwrap();
    let own = Pid::from_u32(st.own_pid);
    let root = Pid::from_u32(pid);
    let Some(p) = st.sys.process(root) else { return Err("gone".into()) };
    if root == own || is_protected(pid, &lower_name(p)) {
        return Err("protected".into());
    }
    if p.start_time() != start {
        return Err("gone".into());
    }
    let mut targets = vec![root];
    let mut seen: HashSet<Pid> = HashSet::from([root]);
    if tree {
        let mut i = 0;
        while i < targets.len() {
            let cur = targets[i];
            let cur_start = st.sys.process(cur).map_or(0, |c| c.start_time());
            for (k, c) in st.sys.processes() {
                // Kind nur, wenn jünger als der Elternprozess (PID-Wiederverwendung) und nicht geschützt
                if c.parent() == Some(cur) && *k != own && c.start_time() >= cur_start
                    && !is_protected(k.as_u32(), &lower_name(c)) && seen.insert(*k)
                {
                    targets.push(*k);
                }
            }
            i += 1;
        }
    }
    let total = targets.len() as u32;
    let mut ended = 0;
    for t in targets.iter().rev() {
        if st.sys.process(*t).is_some_and(|pr| pr.kill()) {
            ended += 1;
        }
    }
    if ended == 0 { Err("denied".into()) } else { Ok((ended, total)) }
}

#[tauri::command]
fn get_priority(pid: u32) -> Option<&'static str> {
    winapi::get_priority(pid)
}

#[tauri::command]
fn set_priority(pid: u32, start: u64, level: String, state: tauri::State<Mutex<State>>) -> Result<(), String> {
    let st = state.lock().unwrap();
    let Some(p) = st.sys.process(Pid::from_u32(pid)) else { return Err("gone".into()) };
    if is_protected(pid, &lower_name(p)) || p.start_time() != start {
        return Err("protected".into());
    }
    winapi::set_priority(pid, &level)
}

/// Tabs aller Browserfenster (UI Automation läuft außerhalb der Sperre, ein Durchlauf kann Sekunden dauern).
#[tauri::command]
async fn list_tabs(state: tauri::State<'_, Mutex<State>>) -> Result<Vec<tabs::Tab>, String> {
    let browser_of: HashMap<u32, &'static str> = {
        let st = state.lock().unwrap();
        st.sys.processes().iter().filter_map(|(pid, p)| browsers::id_of(&lower_name(p)).map(|id| (pid.as_u32(), id))).collect()
    };
    tauri::async_runtime::spawn_blocking(move || tabs::list(browser_of)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn activate_tab(hwnd: isize, pid: u32, idx: u32, title: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || tabs::activate(hwnd, pid, idx, title)).await.map_err(|e| e.to_string())?
}

/// Last je Firefox-Tab: öffnet about:processes kurz, liest es und schließt es wieder.
#[tauri::command]
async fn firefox_load() -> Result<Vec<tabs::Load>, String> {
    let exe = browsers::exe_path("firefox").ok_or("nofirefox")?;
    tauri::async_runtime::spawn_blocking(move || tabs::firefox_load(exe)).await.map_err(|e| e.to_string())?
}

/// Inhalt der Datei NOTICE (Urheber, Lizenz, Nutzungsstatistik) für den Knopf „Hinweise“.
#[tauri::command]
fn notice_text() -> &'static str {
    include_str!("../../NOTICE")
}

/// Hauptfenster offen: Statistik im Hintergrund.
#[tauri::command]
fn usage_begin() {
    usage::begin();
}

fn main() {
    usage::start_clock();
    let installed = browsers::installed();
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    let state = Mutex::new(State {
        sys,
        nets: Networks::new_with_refreshed_list(),
        last: Instant::now(),
        own_pid: std::process::id(),
        installed,
        services: HashMap::new(),
        tick: 0,
    });
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![snapshot, end_process, get_priority, set_priority, list_tabs, activate_tab, firefox_load, usage_begin, notice_text])
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                fit_work_area(&w);
                // Die Oberfläche zeigt das Fenster, sobald Sprache und Darstellung stehen; zur Sicherheit spätestens nach 3 s.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if !w.is_visible().unwrap_or(true) {
                        let _ = w.show();
                    }
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Alltaskmanager konnte nicht gestartet werden")
        .run(|_, ev| {
            if let tauri::RunEvent::Exit = ev {
                usage::on_exit();
            }
        });
}

/// Startgröße 1180×720 (logisch), aber nie größer als der Arbeitsbereich des Bildschirms
/// (ohne Taskleiste, mit Rand); das Fenster wird darin zentriert.
fn fit_work_area(w: &tauri::WebviewWindow) {
    let m = match w.current_monitor() {
        Ok(Some(m)) => m,
        _ => match w.primary_monitor() { Ok(Some(m)) => m, _ => return },
    };
    let (Ok(outer), Ok(inner)) = (w.outer_size(), w.inner_size()) else { return };
    let (wa, sf) = (m.work_area(), m.scale_factor());
    let fw = outer.width.saturating_sub(inner.width);
    let fh = outer.height.saturating_sub(inner.height);
    let gap = (16.0 * sf) as u32;
    let iw = ((1180.0 * sf) as u32).min(wa.size.width.saturating_sub(fw + 2 * gap));
    let ih = ((720.0 * sf) as u32).min(wa.size.height.saturating_sub(fh + 2 * gap));
    let _ = w.set_size(tauri::PhysicalSize::new(iw, ih));
    let x = wa.position.x + (wa.size.width.saturating_sub(iw + fw) / 2) as i32;
    let y = wa.position.y + (wa.size.height.saturating_sub(ih + fh) / 2) as i32;
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
}

#[cfg(test)]
mod tests {
    use super::parent_ok;
    #[test]
    fn reused_pid_is_no_parent() {
        assert!(parent_ok(100, 200));
        assert!(parent_ok(200, 200));
        assert!(!parent_ok(300, 200));
    }
}
