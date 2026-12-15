//! Dünne Windows-Schicht: Dienste je Prozess, Fenstertitel, Prozesspriorität.
use std::collections::HashMap;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// PID -> Anzeigenamen der Dienste, die in diesem Prozess laufen (z. B. svchost.exe).
pub fn services() -> HashMap<u32, Vec<String>> {
    let mut out: HashMap<u32, Vec<String>> = HashMap::new();
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) else { return out };
        let (mut needed, mut count, mut resume) = (0u32, 0u32, 0u32);
        let _ = EnumServicesStatusExW(scm, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_ACTIVE, None, &mut needed, &mut count, Some(&mut resume), PCWSTR::null());
        if needed > 0 {
            // u64-Puffer: 8-Byte-Ausrichtung für ENUM_SERVICE_STATUS_PROCESSW
            let mut store = vec![0u64; (needed as usize + 8192) / 8];
            let len = store.len() * 8;
            let buf = std::slice::from_raw_parts_mut(store.as_mut_ptr() as *mut u8, len);
            resume = 0;
            if EnumServicesStatusExW(scm, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_ACTIVE, Some(buf), &mut needed, &mut count, Some(&mut resume), PCWSTR::null()).is_ok() {
                let items = std::slice::from_raw_parts(store.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, count as usize);
                for it in items {
                    let name = it.lpDisplayName.to_string().unwrap_or_default();
                    out.entry(it.ServiceStatusProcess.dwProcessId).or_default().push(name);
                }
            }
        }
        let _ = CloseServiceHandle(scm);
    }
    out
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let map = &mut *(lp.0 as *mut HashMap<u32, String>);
    if IsWindowVisible(hwnd).as_bool() {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 {
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(hwnd, &mut buf);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if n > 0 {
                map.entry(pid).or_insert_with(|| String::from_utf16_lossy(&buf[..n as usize]));
            }
        }
    }
    BOOL(1)
}

/// PID -> Titel des ersten sichtbaren Fensters (bei Browsern: aktiver Tab).
pub fn window_titles() -> HashMap<u32, String> {
    let mut map: HashMap<u32, String> = HashMap::new();
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut map as *mut _ as isize));
    }
    map
}

fn class_of(level: &str) -> Option<PROCESS_CREATION_FLAGS> {
    Some(match level {
        "low" => IDLE_PRIORITY_CLASS,
        "below" => BELOW_NORMAL_PRIORITY_CLASS,
        "normal" => NORMAL_PRIORITY_CLASS,
        "above" => ABOVE_NORMAL_PRIORITY_CLASS,
        "high" => HIGH_PRIORITY_CLASS,
        _ => return None,
    })
}

pub fn get_priority(pid: u32) -> Option<&'static str> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let c = GetPriorityClass(h);
        let _ = CloseHandle(h);
        Some(match PROCESS_CREATION_FLAGS(c) {
            x if x == IDLE_PRIORITY_CLASS => "low",
            x if x == BELOW_NORMAL_PRIORITY_CLASS => "below",
            x if x == NORMAL_PRIORITY_CLASS => "normal",
            x if x == ABOVE_NORMAL_PRIORITY_CLASS => "above",
            x if x == HIGH_PRIORITY_CLASS => "high",
            _ => return None,
        })
    }
}

pub fn set_priority(pid: u32, level: &str) -> Result<(), String> {
    let class = class_of(level).ok_or("level")?;
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|_| "denied")?;
        let r = SetPriorityClass(h, class);
        let _ = CloseHandle(h);
        r.map_err(|_| "denied".to_string())
    }
}
