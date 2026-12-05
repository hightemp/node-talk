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
    #[cfg(target_os = "linux")]
    if let Some(env) = crate::host_env::host_env(std::env::vars_os()) {
        return open_on_host(path.as_os_str(), env);
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Opens `target` with the desktop's launcher (xdg-open first) in the host's
/// environment, not the AppImage's (see `host_env`).
#[cfg(all(target_os = "linux", not(test)))]
fn open_on_host(
    target: &std::ffi::OsStr,
    env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
) -> Result<(), String> {
    use std::process::Stdio;
    let mut last = String::from("no launcher");
    for mut cmd in open::commands(target) {
        cmd.env_clear()
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match cmd.spawn() {
            Ok(mut child) => {
                // xdg-open may wait for the viewer: reap it off this thread.
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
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
    #[cfg(target_os = "linux")]
    if let Some(env) = crate::host_env::host_env(std::env::vars_os()) {
        return open_on_host(std::ffi::OsStr::new(url), env);
    }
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
