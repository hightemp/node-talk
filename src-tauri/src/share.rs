//! "Share to NodeTalk" on Android (T-1105). The plugin keeps the last
//! share; [`ShareReceived`] tells the UI to come and [`take_share`] it,
//! and the UI picks the peer. The UI also asks once at start, so a share
//! that launched the app is not lost before the UI listens.

use nodetalk_core::api::{ApiError, ApiErrorKind};
use tauri_plugin_nodetalk_android::SharedContent;
use tauri_specta::Event;

/// Something was shared with the app; call `take_share`.
#[derive(Debug, Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct ShareReceived;

/// A share as the UI sees it: one text and the documents to send.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct IncomingShare {
    /// Text to send as a message (with the subject in front if it adds
    /// anything, like a page title before its link).
    pub text: Option<String>,
    /// `content://` URIs; `local_files` turns them into files.
    pub uris: Vec<String>,
}

impl From<SharedContent> for IncomingShare {
    fn from(c: SharedContent) -> Self {
        let text = match (c.subject, c.text) {
            (Some(subject), Some(text)) if !text.contains(subject.trim()) => {
                Some(format!("{}\n{text}", subject.trim()))
            }
            // A subject alone ("Photo", a file name) says nothing new.
            (_, text) => text,
        };
        Self { text, uris: c.uris }
    }
}

/// The pending share, if any; taking it clears it.
#[tauri::command]
#[specta::specta]
pub async fn take_share(
    app: tauri::AppHandle<crate::AppRuntime>,
) -> Result<Option<IncomingShare>, ApiError> {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    app.nodetalk_android()
        .take_share()
        .map(|s| s.map(IncomingShare::from))
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidState, e))
}

/// Forwards the plugin's "shared" signal to the UI.
#[cfg_attr(test, allow(dead_code))]
pub fn listen(app: &tauri::AppHandle<crate::AppRuntime>) {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    let handle = app.clone();
    let result = app.nodetalk_android().on_share(move || {
        if let Err(e) = ShareReceived.emit(&handle) {
            tracing::warn!(error = %e, "share event not delivered");
        }
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "share target unavailable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(text: Option<&str>, subject: Option<&str>) -> IncomingShare {
        SharedContent {
            text: text.map(Into::into),
            subject: subject.map(Into::into),
            uris: vec!["content://a/1".into()],
        }
        .into()
    }

    #[test]
    fn the_subject_goes_in_front_only_when_it_adds_something() {
        assert_eq!(
            share(Some("https://x.org/a"), Some("Page title"))
                .text
                .as_deref(),
            Some("Page title\nhttps://x.org/a")
        );
        assert_eq!(
            share(Some("Page title https://x.org"), Some("Page title"))
                .text
                .as_deref(),
            Some("Page title https://x.org")
        );
        assert_eq!(share(None, Some("IMG_1.jpg")).text, None);
        assert_eq!(share(Some("hi"), None).text.as_deref(), Some("hi"));
        assert_eq!(share(None, None).uris, vec!["content://a/1".to_owned()]);
    }
}
