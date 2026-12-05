//! T-1402: the WebView may use the camera (photo attachments) and nothing
//! else it can ask for. The page is our own bundle (CSP blocks remote
//! code), so the camera is granted without a WebView prompt; the OS still
//! asks the user (macOS TCC, Android runtime permission, Windows privacy
//! settings). Linux WebKitGTK also needs its media stream switched on.

use tauri::webview::{PermissionKind, PermissionResponse};

/// The answer to a permission request from the WebView.
pub fn decide(kind: &PermissionKind) -> PermissionResponse {
    match kind {
        PermissionKind::Camera => PermissionResponse::Allow,
        // Clipboard reads and notifications keep the WebView's default
        // handling; the app does not use the web APIs for anything else.
        PermissionKind::ClipboardRead | PermissionKind::Notifications => {
            PermissionResponse::Default
        }
        _ => PermissionResponse::Deny,
    }
}

/// `getUserMedia` is off in WebKitGTK unless the setting is on.
#[cfg(all(target_os = "linux", not(test)))]
pub fn enable_media_stream<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    let _ = window.with_webview(|wv| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(settings) = wv.inner().settings() {
            settings.set_enable_media_stream(true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_camera_is_granted() {
        assert!(matches!(
            decide(&PermissionKind::Camera),
            PermissionResponse::Allow
        ));
        for kind in [
            PermissionKind::Microphone,
            PermissionKind::DisplayCapture,
            PermissionKind::Geolocation,
        ] {
            assert!(
                matches!(decide(&kind), PermissionResponse::Deny),
                "{kind:?}"
            );
        }
        assert!(matches!(
            decide(&PermissionKind::Notifications),
            PermissionResponse::Default
        ));
    }
}
