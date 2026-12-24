use std::process::Command;

fn main() {
    // Oberfläche ohne Kommentare nach ../build/ui bauen; bricht bei internen Vermerken ab.
    println!("cargo:rerun-if-changed=../src");
    println!("cargo:rerun-if-changed=../tools/ui-build.mjs");
    let ok = Command::new("node")
        .arg("../tools/ui-build.mjs")
        .status()
        .expect("node nicht gefunden (für tools/ui-build.mjs nötig)")
        .success();
    assert!(ok, "tools/ui-build.mjs fehlgeschlagen");
    tauri_build::build()
}
