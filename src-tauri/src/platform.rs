//! Thin wrappers over platform plugins, stubbed in unit tests (the mock
//! runtime has no opener and tests must not launch applications).

use std::path::Path;

#[cfg(not(test))]
pub fn open_path(app: &tauri::AppHandle<crate::AppRuntime>, path: &Path) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    // Android needs a content URI from a FileProvider (T-1104).
    if cfg!(target_os = "android") {
        use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
        return app
            .nodetalk_android()
            .open_file(path, None)
            .map_err(|e| e.to_string());
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(not(test))]
pub fn reveal_path(app: &tauri::AppHandle<crate::AppRuntime>, path: &Path) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    // No file manager to point at: show the system downloads list.
    if cfg!(target_os = "android") {
        use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
        return app
            .nodetalk_android()
            .open_downloads()
            .map_err(|e| e.to_string());
    }
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

#[cfg(not(test))]
pub fn open_url(app: &tauri::AppHandle<crate::AppRuntime>, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
pub fn open_path(_: &tauri::AppHandle<crate::AppRuntime>, _: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
pub fn reveal_path(_: &tauri::AppHandle<crate::AppRuntime>, _: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
pub fn open_url(_: &tauri::AppHandle<crate::AppRuntime>, _: &str) -> Result<(), String> {
    Ok(())
}
