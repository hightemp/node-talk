//! Tauri shell: wires `nodetalk-core` to the WebView (commands, events,
//! window, tray). No business logic lives here.

mod commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .run(tauri::generate_context!())
        .expect("error while running NodeTalk");
}
