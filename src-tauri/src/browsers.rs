//! Browser-Erkennung (installiert/laufend) und Einordnung der Prozesstypen.
//! Rein lesend: Prozessname und Kommandozeile, keine Eingriffe in den Browser.

use std::path::PathBuf;

#[derive(Clone)]
pub struct Browser {
    pub id: &'static str,
    pub name: &'static str,
    exe: &'static str,
    /// Relative Pfade unter ProgramFiles / ProgramFiles(x86) / LocalAppData
    paths: &'static [&'static str],
}

const BROWSERS: &[Browser] = &[
    Browser { id: "chrome", name: "Google Chrome", exe: "chrome.exe", paths: &["Google\\Chrome\\Application\\chrome.exe"] },
    Browser { id: "edge", name: "Microsoft Edge", exe: "msedge.exe", paths: &["Microsoft\\Edge\\Application\\msedge.exe"] },
    Browser { id: "firefox", name: "Mozilla Firefox", exe: "firefox.exe", paths: &["Mozilla Firefox\\firefox.exe"] },
    Browser { id: "brave", name: "Brave", exe: "brave.exe", paths: &["BraveSoftware\\Brave-Browser\\Application\\brave.exe"] },
    Browser { id: "opera", name: "Opera", exe: "opera.exe", paths: &["Programs\\Opera\\opera.exe", "Opera\\opera.exe"] },
    Browser { id: "vivaldi", name: "Vivaldi", exe: "vivaldi.exe", paths: &["Vivaldi\\Application\\vivaldi.exe"] },
];

pub enum Class {
    Browser { id: &'static str, name: &'static str, ty: &'static str, raw: String },
    /// msedgewebview2.exe gehört zu anderen Apps, nicht zu Edge.
    WebView,
    Other,
}

fn roots() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"].iter().filter_map(|v| std::env::var_os(v).map(PathBuf::from)).collect()
}

fn find_exe(b: &Browser, roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().flat_map(|r| b.paths.iter().map(move |p| r.join(p))).find(|p| p.exists())
}

/// Installierte Browser (Standardpfade). Läuft einmal beim Start.
pub fn installed() -> Vec<Browser> {
    let roots = roots();
    BROWSERS.iter().filter(|b| find_exe(b, &roots).is_some()).cloned().collect()
}

/// Pfad der Browser-Exe am Standardort.
pub fn exe_path(id: &str) -> Option<PathBuf> {
    find_exe(BROWSERS.iter().find(|b| b.id == id)?, &roots())
}

pub fn is_browser_name(lname: &str) -> bool {
    id_of(lname).is_some()
}

pub fn id_of(lname: &str) -> Option<&'static str> {
    BROWSERS.iter().find(|b| b.exe == lname).map(|b| b.id)
}

pub fn classify(lname: &str, cmd: &[String]) -> Class {
    if lname == "msedgewebview2.exe" {
        return Class::WebView;
    }
    let Some(b) = BROWSERS.iter().find(|b| b.exe == lname) else { return Class::Other };
    let arg = |prefix: &str| cmd.iter().find_map(|a| a.strip_prefix(prefix)).map(str::to_owned);
    let (ty, raw) = if b.id == "firefox" {
        // Firefox: "-contentproc ... <typ>" am Ende der Kommandozeile
        if cmd.iter().any(|a| a == "-contentproc") {
            let kind = cmd.last().cloned().unwrap_or_default();
            let ty = match kind.as_str() {
                "tab" => "type-tab",
                "gpu" => "type-gpu",
                "socket" => "type-network",
                _ => "type-utility",
            };
            (ty, kind)
        } else {
            ("type-main", String::new())
        }
    } else {
        match arg("--type=") {
            None => ("type-main", String::new()),
            Some(t) => {
                let ty = match t.as_str() {
                    "renderer" if cmd.iter().any(|a| a.starts_with("--extension-process")) => "type-extension",
                    "renderer" => "type-tab",
                    "gpu-process" => "type-gpu",
                    "utility" if cmd.iter().any(|a| a.contains("NetworkService")) => "type-network",
                    _ => "type-utility",
                };
                (ty, format!("--type={t}"))
            }
        }
    };
    Class::Browser { id: b.id, name: b.name, ty, raw }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ty(name: &str, args: &[&str]) -> &'static str {
        let cmd: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match classify(name, &cmd) {
            Class::Browser { ty, .. } => ty,
            Class::WebView => "webview",
            Class::Other => "other",
        }
    }
    #[test]
    fn chromium_types() {
        assert_eq!(ty("chrome.exe", &["chrome.exe"]), "type-main");
        assert_eq!(ty("chrome.exe", &["chrome.exe", "--type=renderer"]), "type-tab");
        assert_eq!(ty("msedge.exe", &["x", "--type=gpu-process"]), "type-gpu");
        assert_eq!(ty("chrome.exe", &["x", "--type=utility", "--utility-sub-type=network.mojom.NetworkService"]), "type-network");
        assert_eq!(ty("chrome.exe", &["x", "--type=renderer", "--extension-process"]), "type-extension");
    }
    #[test]
    fn firefox_and_others() {
        assert_eq!(ty("firefox.exe", &["firefox.exe"]), "type-main");
        assert_eq!(ty("firefox.exe", &["f", "-contentproc", "1", "tab"]), "type-tab");
        assert_eq!(ty("msedgewebview2.exe", &[]), "webview");
        assert_eq!(ty("notepad.exe", &[]), "other");
    }
}
