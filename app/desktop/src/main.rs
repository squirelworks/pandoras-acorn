// Acorn desktop shell: a window around the web app. Discs install through the
// web UI (tray or folder) exactly as in the PWA; native file access comes later.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Acorn");
}
