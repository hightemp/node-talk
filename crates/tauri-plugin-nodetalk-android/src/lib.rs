//! Android bridge for NodeTalk (T-1102, PRD §5.13).
//!
//! * keeps a Wi-Fi **multicast lock** while the app runs: without it
//!   Android drops the broadcast/multicast datagrams discovery relies on;
//! * reports whether the device is on a **local network** (Wi-Fi or
//!   Ethernet) for the network diagnostics;
//! * reports and requests the **battery optimization exemption** that
//!   keeps the core reachable in the background (foreground service:
//!   T-1103).
//!
//! The POST_NOTIFICATIONS permission goes through
//! `tauri-plugin-notification`, which already implements it.
//!
//! On other platforms every call answers with what a desktop has: a
//! local network, no battery restrictions.

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[cfg(target_os = "android")]
    #[error(transparent)]
    PluginInvoke(#[from] tauri::plugin::mobile::PluginInvokeError),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The network the device is on now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    /// Any network at all.
    pub connected: bool,
    /// Wi-Fi or Ethernet: other devices on the LAN can be reached.
    pub local: bool,
}

/// Background restrictions that affect staying reachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryState {
    /// The app is exempt from battery optimization (Doze app standby).
    pub ignoring_optimizations: bool,
}

/// A `content://` document copied into the cache (T-1104).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ImportedFile {
    pub path: String,
    pub name: String,
    pub size: u64,
}

/// Whether a path from a picker is an Android content URI.
pub fn is_content_uri(path: &str) -> bool {
    path.starts_with("content://")
}

/// Shared storage as apps with "all files access" see it (T-1507).
pub const PRIMARY_STORAGE: &str = "/storage/emulated/0";

/// The folder behind a tree URI from the system folder picker
/// (`ACTION_OPEN_DOCUMENT_TREE`), when it lies on the device's storage:
/// the core shares it by path, which "all files access" allows (T-1507).
/// Cloud providers and anything that does not map cleanly give `None`.
pub fn tree_uri_path(uri: &str) -> Option<std::path::PathBuf> {
    let rest = uri.strip_prefix("content://")?;
    let (authority, rest) = rest.split_once('/')?;
    let encoded = rest.strip_prefix("tree/")?;
    let doc = percent_decode(encoded.split('/').next()?)?;
    let path = match authority {
        "com.android.externalstorage.documents" => {
            let (volume, sub) = doc.split_once(':')?;
            let base = match volume {
                "primary" => PRIMARY_STORAGE.to_owned(),
                "home" => format!("{PRIMARY_STORAGE}/Documents"),
                v if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => {
                    format!("/storage/{v}")
                }
                _ => return None,
            };
            if sub.is_empty() {
                base
            } else {
                format!("{base}/{sub}")
            }
        }
        "com.android.providers.downloads.documents" => match doc.as_str() {
            "downloads" => format!("{PRIMARY_STORAGE}/Download"),
            d => d
                .strip_prefix("raw:")
                .filter(|p| p.starts_with('/'))?
                .to_owned(),
        },
        _ => return None,
    };
    let clean = path
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains('\0'));
    clean.then(|| std::path::PathBuf::from(path.trim_end_matches('/')))
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What another app shared with NodeTalk (T-1105, `ACTION_SEND`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct SharedContent {
    #[serde(default)]
    pub text: Option<String>,
    /// Usually the page title when a browser shares a link.
    #[serde(default)]
    pub subject: Option<String>,
    /// `content://` documents; Kotlin already drops everything else.
    #[serde(default)]
    pub uris: Vec<String>,
}

impl SharedContent {
    /// Keeps only content URIs (a second check after Kotlin's) and
    /// returns `None` when nothing is left to share.
    pub fn sanitized(mut self) -> Option<Self> {
        self.uris.retain(|u| is_content_uri(u));
        let blank = |s: &Option<String>| s.as_deref().is_none_or(|t| t.trim().is_empty());
        if blank(&self.text) {
            self.text = None;
        }
        if blank(&self.subject) {
            self.subject = None;
        }
        (self.text.is_some() || !self.uris.is_empty()).then_some(self)
    }
}

/// A notification as Android shows it (T-1107). Labels come translated.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidNotice {
    /// `"message"`, `"file"` or `"peer"` (trust request).
    pub kind: String,
    pub peer_id: String,
    pub title: String,
    pub body: String,
    /// Newest message, so "Mark read" marks up to it.
    pub msg_id: Option<String>,
    /// Lock screen text instead of the content.
    pub hidden: String,
    pub messages_channel: String,
    pub files_channel: String,
    pub reply: String,
    pub reply_hint: String,
    pub mark_read: String,
    pub you: String,
}

/// What the user did with a notification.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum NoticeAction {
    /// Inline "Reply".
    Reply {
        peer_id: String,
        text: String,
        msg_id: Option<String>,
    },
    /// "Mark read".
    Read {
        peer_id: String,
        msg_id: Option<String>,
    },
    /// Tapped: open this chat (empty: just the app).
    Open { peer_id: String },
    /// The system refused an update package (T-1208).
    #[serde(rename = "install_failed")]
    InstallFailed {
        #[serde(default)]
        text: Option<String>,
    },
}

/// Result of handing an APK to the system installer (T-1208).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApkInstall {
    /// "Install unknown apps" is off; its settings screen was opened.
    NeedsPermission,
    /// The system confirmation is on its way.
    Started,
}

/// Text of the foreground service notification (T-1103).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceNotice {
    pub title: String,
    pub text: String,
    /// Channel name shown in Android's notification settings.
    pub channel: String,
}

/// Handle to the bridge, from [`NodeTalkAndroidExt::nodetalk_android`].
pub struct NodeTalkAndroid<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: tauri::plugin::PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    _runtime: std::marker::PhantomData<fn() -> R>,
}

#[cfg(target_os = "android")]
impl<R: Runtime> NodeTalkAndroid<R> {
    fn call<T: serde::de::DeserializeOwned>(&self, command: &str) -> Result<T> {
        Ok(self.handle.run_mobile_plugin(command, ())?)
    }

    pub fn acquire_multicast_lock(&self) -> Result<()> {
        self.call::<serde_json::Value>("acquireMulticastLock")
            .map(|_| ())
    }

    pub fn network_state(&self) -> Result<NetworkState> {
        self.call("networkState")
    }

    pub fn battery_state(&self) -> Result<BatteryState> {
        self.call("batteryState")
    }

    /// Opens the system dialog that exempts the app; resolves once shown.
    pub fn request_battery_exemption(&self) -> Result<()> {
        self.call::<serde_json::Value>("requestBatteryExemption")
            .map(|_| ())
    }

    /// Starts the foreground service, or updates its notification.
    pub fn start_service(&self, notice: &ServiceNotice) -> Result<()> {
        self.handle
            .run_mobile_plugin::<serde_json::Value>("startService", notice)?;
        Ok(())
    }

    pub fn stop_service(&self) -> Result<()> {
        self.call::<serde_json::Value>("stopService").map(|_| ())
    }

    /// The public Download folder.
    pub fn downloads_dir(&self) -> Result<std::path::PathBuf> {
        #[derive(Deserialize)]
        struct Dir {
            path: String,
        }
        Ok(self.call::<Dir>("downloadsDir")?.path.into())
    }

    /// Asks for storage access where it is needed (Android 8-9); returns
    /// whether it is granted now.
    pub fn ensure_storage_permission(&self) -> Result<bool> {
        #[derive(Deserialize)]
        struct Granted {
            granted: bool,
        }
        Ok(self.call::<Granted>("ensureStoragePermission")?.granted)
    }

    pub fn import_uri(&self, uri: &str) -> Result<ImportedFile> {
        Ok(self
            .handle
            .run_mobile_plugin("importUri", serde_json::json!({ "uri": uri }))?)
    }

    pub fn open_file(&self, path: &std::path::Path, mime: Option<&str>) -> Result<()> {
        self.handle.run_mobile_plugin::<serde_json::Value>(
            "openFile",
            serde_json::json!({ "path": path, "mime": mime }),
        )?;
        Ok(())
    }

    pub fn open_downloads(&self) -> Result<()> {
        self.call::<serde_json::Value>("openDownloads").map(|_| ())
    }

    pub fn copy_to_uri(&self, path: &std::path::Path, uri: &str) -> Result<()> {
        self.handle.run_mobile_plugin::<serde_json::Value>(
            "copyToUri",
            serde_json::json!({ "path": path, "uri": uri }),
        )?;
        Ok(())
    }

    /// The share waiting to be handled, taken (asked again: `None`).
    pub fn take_share(&self) -> Result<Option<SharedContent>> {
        Ok(self.call::<SharedContent>("takeShare")?.sanitized())
    }

    /// Shows (or updates) a notification (T-1107).
    pub fn notify(&self, notice: &AndroidNotice) -> Result<()> {
        self.handle
            .run_mobile_plugin::<serde_json::Value>("notify", notice)?;
        Ok(())
    }

    /// Removes a peer's conversation notification (read elsewhere).
    pub fn cancel_peer(&self, peer_id: &str) -> Result<()> {
        self.handle.run_mobile_plugin::<serde_json::Value>(
            "cancelPeer",
            serde_json::json!({ "peerId": peer_id }),
        )?;
        Ok(())
    }

    /// Whether the app is on screen now.
    pub fn app_foreground(&self) -> Result<bool> {
        #[derive(Deserialize)]
        struct State {
            foreground: bool,
        }
        Ok(self.call::<State>("appState")?.foreground)
    }

    /// Calls `f` for every notification action (reply, read, open).
    pub fn on_notice_action(&self, f: impl Fn(NoticeAction) + Send + Sync + 'static) -> Result<()> {
        #[derive(Serialize)]
        struct Args {
            handler: tauri::ipc::Channel<serde_json::Value>,
        }
        let handler = tauri::ipc::Channel::new(move |body: tauri::ipc::InvokeResponseBody| {
            if let Ok(action) = body.deserialize::<NoticeAction>() {
                f(action);
            }
            Ok(())
        });
        self.handle
            .run_mobile_plugin::<serde_json::Value>("setNoticeHandler", Args { handler })?;
        Ok(())
    }

    /// Hands a verified APK to PackageInstaller (T-1208).
    pub fn install_apk(&self, path: &std::path::Path) -> Result<ApkInstall> {
        #[derive(Deserialize)]
        struct Status {
            status: ApkInstall,
        }
        Ok(self
            .handle
            .run_mobile_plugin::<Status>("installApk", serde_json::json!({ "path": path }))?
            .status)
    }

    /// The system folder picker; the tree URI, or `None` when cancelled
    /// (T-1507). Blocks until the user is done: call off the main thread.
    pub fn pick_folder(&self) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Picked {
            #[serde(default)]
            uri: Option<String>,
        }
        Ok(self
            .call::<Picked>("pickFolder")?
            .uri
            .filter(|u| is_content_uri(u)))
    }

    /// Whether NodeTalk may read and write shared storage by path ("all
    /// files access" on Android 11+, the storage permissions before).
    pub fn storage_access(&self) -> Result<bool> {
        #[derive(Deserialize)]
        struct Granted {
            granted: bool,
        }
        Ok(self.call::<Granted>("storageAccess")?.granted)
    }

    /// Opens the system screen (or prompt) that grants storage access.
    pub fn request_storage_access(&self) -> Result<()> {
        self.call::<serde_json::Value>("requestStorageAccess")
            .map(|_| ())
    }

    /// The device name from Android settings, else the model (T-1106).
    pub fn device_name(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct Name {
            name: String,
        }
        Ok(self.call::<Name>("deviceName")?.name)
    }

    /// Colors the system bar strips like the UI background (T-1106).
    pub fn set_bars(&self, color: &str, dark: bool) -> Result<()> {
        self.handle.run_mobile_plugin::<serde_json::Value>(
            "setBars",
            serde_json::json!({ "color": color, "dark": dark }),
        )?;
        Ok(())
    }

    /// Calls `f` whenever something is shared, at once if a share waits.
    pub fn on_share(&self, f: impl Fn() + Send + Sync + 'static) -> Result<()> {
        #[derive(Serialize)]
        struct Args {
            handler: tauri::ipc::Channel<serde_json::Value>,
        }
        let handler = tauri::ipc::Channel::new(move |_| {
            f();
            Ok(())
        });
        self.handle
            .run_mobile_plugin::<serde_json::Value>("setShareHandler", Args { handler })?;
        Ok(())
    }
}

#[cfg(not(target_os = "android"))]
impl<R: Runtime> NodeTalkAndroid<R> {
    pub fn acquire_multicast_lock(&self) -> Result<()> {
        Ok(())
    }

    pub fn network_state(&self) -> Result<NetworkState> {
        Ok(NetworkState {
            connected: true,
            local: true,
        })
    }

    pub fn battery_state(&self) -> Result<BatteryState> {
        Ok(BatteryState {
            ignoring_optimizations: true,
        })
    }

    pub fn request_battery_exemption(&self) -> Result<()> {
        Ok(())
    }

    /// Desktop processes keep running anyway.
    pub fn start_service(&self, _notice: &ServiceNotice) -> Result<()> {
        Ok(())
    }

    pub fn stop_service(&self) -> Result<()> {
        Ok(())
    }

    /// Desktop uses the shell's own downloads folder.
    pub fn downloads_dir(&self) -> Result<std::path::PathBuf> {
        Err(Error::Other("not on Android".into()))
    }

    pub fn ensure_storage_permission(&self) -> Result<bool> {
        Ok(true)
    }

    pub fn import_uri(&self, uri: &str) -> Result<ImportedFile> {
        Err(Error::Other(format!(
            "content URIs exist on Android only: {uri}"
        )))
    }

    pub fn open_file(&self, _path: &std::path::Path, _mime: Option<&str>) -> Result<()> {
        Err(Error::Other("not on Android".into()))
    }

    pub fn open_downloads(&self) -> Result<()> {
        Err(Error::Other("not on Android".into()))
    }

    pub fn copy_to_uri(&self, _path: &std::path::Path, uri: &str) -> Result<()> {
        Err(Error::Other(format!(
            "content URIs exist on Android only: {uri}"
        )))
    }

    /// Desktop notifications go through tauri-plugin-notification.
    pub fn notify(&self, _notice: &AndroidNotice) -> Result<()> {
        Err(Error::Other("not on Android".into()))
    }

    pub fn cancel_peer(&self, _peer_id: &str) -> Result<()> {
        Ok(())
    }

    /// Desktop asks the window instead.
    pub fn app_foreground(&self) -> Result<bool> {
        Err(Error::Other("not on Android".into()))
    }

    pub fn on_notice_action(
        &self,
        _f: impl Fn(NoticeAction) + Send + Sync + 'static,
    ) -> Result<()> {
        Ok(())
    }

    /// Desktop installs through tauri-plugin-updater.
    pub fn install_apk(&self, _path: &std::path::Path) -> Result<ApkInstall> {
        Err(Error::Other("not on Android".into()))
    }

    /// Desktop pickers go through the dialog plugin.
    pub fn pick_folder(&self) -> Result<Option<String>> {
        Err(Error::Other("not on Android".into()))
    }

    /// Desktops read files by path.
    pub fn storage_access(&self) -> Result<bool> {
        Ok(true)
    }

    pub fn request_storage_access(&self) -> Result<()> {
        Ok(())
    }

    /// Desktop names come from the host name in the core.
    pub fn device_name(&self) -> Result<String> {
        Err(Error::Other("not on Android".into()))
    }

    /// Desktop windows draw their own frame.
    pub fn set_bars(&self, _color: &str, _dark: bool) -> Result<()> {
        Ok(())
    }

    /// Desktop has no share sheet; files arrive by drag and drop.
    pub fn take_share(&self) -> Result<Option<SharedContent>> {
        Ok(None)
    }

    pub fn on_share(&self, _f: impl Fn() + Send + Sync + 'static) -> Result<()> {
        Ok(())
    }
}

/// Access to the bridge from an app handle, window or webview.
pub trait NodeTalkAndroidExt<R: Runtime> {
    fn nodetalk_android(&self) -> &NodeTalkAndroid<R>;
}

impl<R: Runtime, T: Manager<R>> NodeTalkAndroidExt<R> for T {
    fn nodetalk_android(&self) -> &NodeTalkAndroid<R> {
        self.state::<NodeTalkAndroid<R>>().inner()
    }
}

/// Registers the bridge and takes the multicast lock right away, before
/// the core starts discovery.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("nodetalk-android")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            let bridge = NodeTalkAndroid::<R> {
                handle: api.register_android_plugin("org.nodetalk.android", "NodeTalkPlugin")?,
            };
            #[cfg(not(target_os = "android"))]
            let bridge = {
                let _ = api;
                NodeTalkAndroid::<R> {
                    _runtime: std::marker::PhantomData,
                }
            };
            if let Err(e) = bridge.acquire_multicast_lock() {
                // Discovery degrades to "add by IP"; not fatal.
                eprintln!("nodetalk-android: multicast lock unavailable: {e}");
            }
            app.manage(bridge);
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_answers_like_a_lan_machine() {
        let bridge = NodeTalkAndroid::<tauri::test::MockRuntime> {
            _runtime: std::marker::PhantomData,
        };
        assert!(bridge.acquire_multicast_lock().is_ok());
        assert_eq!(
            bridge.network_state().unwrap(),
            NetworkState {
                connected: true,
                local: true
            }
        );
        assert!(bridge.battery_state().unwrap().ignoring_optimizations);
        assert!(bridge.request_battery_exemption().is_ok());
        let notice = ServiceNotice {
            title: "t".into(),
            text: "x".into(),
            channel: "c".into(),
        };
        assert!(bridge.start_service(&notice).is_ok());
        assert!(bridge.stop_service().is_ok());
        assert!(bridge.storage_access().unwrap());
        assert!(bridge.request_storage_access().is_ok());
        assert!(bridge.pick_folder().is_err());
    }

    #[test]
    fn content_uris_are_told_from_paths() {
        assert!(is_content_uri("content://media/external/images/1"));
        assert!(!is_content_uri("/storage/emulated/0/Download/a.txt"));
        assert!(!is_content_uri("file:///x"));
        let f: ImportedFile = from_json(r#"{"path":"/c/a.jpg","name":"a.jpg","size":3}"#);
        assert_eq!(f.size, 3);
        let bridge = NodeTalkAndroid::<tauri::test::MockRuntime> {
            _runtime: std::marker::PhantomData,
        };
        assert!(
            bridge.import_uri("content://x").is_err(),
            "desktop has none"
        );
        assert!(bridge.downloads_dir().is_err());
        assert!(bridge.ensure_storage_permission().unwrap());
    }

    #[test]
    fn states_use_the_kotlin_field_names() {
        let n: NetworkState = from_json(r#"{"connected":true,"local":false}"#);
        assert_eq!(
            n,
            NetworkState {
                connected: true,
                local: false
            }
        );
        let b: BatteryState = from_json(r#"{"ignoringOptimizations":false}"#);
        assert!(!b.ignoring_optimizations);
    }

    #[test]
    fn shares_keep_text_and_content_uris_only() {
        let s: SharedContent = from_json(
            r#"{"text":"see","subject":"Page","uris":["content://a/1","file:///data/x"]}"#,
        );
        let s = s.sanitized().unwrap();
        assert_eq!(s.uris, vec!["content://a/1".to_owned()]);
        assert_eq!(
            (s.text.as_deref(), s.subject.as_deref()),
            (Some("see"), Some("Page"))
        );
        let empty: SharedContent = from_json("{}");
        assert_eq!(empty.sanitized(), None, "no share pending");
        let junk: SharedContent = from_json(r#"{"text":"  ","uris":["file:///x"]}"#);
        assert_eq!(junk.sanitized(), None);
        let bridge = NodeTalkAndroid::<tauri::test::MockRuntime> {
            _runtime: std::marker::PhantomData,
        };
        assert_eq!(bridge.take_share().unwrap(), None);
        assert!(bridge.on_share(|| {}).is_ok());
        assert!(bridge.device_name().is_err(), "the core names desktops");
        assert!(bridge.set_bars("#ffffff", false).is_ok());
    }

    #[test]
    fn shares_arrive_through_the_trampoline_not_the_main_activity() {
        // Telegram's share sheet starts the receiver with NEW_DOCUMENT |
        // MULTIPLE_TASK: a second MainActivity in its task, in our running
        // process, gets no WebView and stays white. A no-UI activity takes
        // the share and hands it to the one MainActivity.
        let plugin = include_str!("../android/src/main/AndroidManifest.xml");
        let app = include_str!("../../../src-tauri/gen/android/app/src/main/AndroidManifest.xml");
        let share = plugin
            .split("<activity")
            .find(|a| a.contains("org.nodetalk.android.ShareActivity"))
            .expect("ShareActivity declared");
        for action in [
            "android.intent.action.SEND\"",
            "android.intent.action.SEND_MULTIPLE\"",
        ] {
            assert!(share.contains(action), "ShareActivity takes {action}");
            assert!(!app.contains(action), "MainActivity must not take {action}");
        }
        assert!(share.contains("Theme.NoDisplay"));
        assert!(share.contains(r#"android:excludeFromRecents="true""#));
    }

    #[test]
    fn shared_folders_are_reachable_by_path() {
        // T-1507: the core serves shares with std::fs, so it needs "all
        // files access" (11+) or the storage permissions (8-10), and the
        // Kotlin side answers the bridge's commands.
        let plugin = include_str!("../android/src/main/AndroidManifest.xml");
        for perm in [
            "android.permission.MANAGE_EXTERNAL_STORAGE",
            "android.permission.READ_EXTERNAL_STORAGE",
            "android.permission.WRITE_EXTERNAL_STORAGE",
        ] {
            assert!(plugin.contains(perm), "{perm}");
        }
        let kotlin = include_str!("../android/src/main/java/NodeTalkPlugin.kt");
        for cmd in [
            "fun pickFolder(",
            "fun storageAccess(",
            "fun requestStorageAccess(",
        ] {
            assert!(kotlin.contains(cmd), "{cmd}");
        }
    }

    #[test]
    fn notice_actions_use_the_kotlin_shape() {
        assert_eq!(
            from_json::<NoticeAction>(r#"{"action":"reply","peerId":"p","text":"ok","msgId":"m"}"#),
            NoticeAction::Reply {
                peer_id: "p".into(),
                text: "ok".into(),
                msg_id: Some("m".into())
            }
        );
        assert_eq!(
            from_json::<NoticeAction>(r#"{"action":"read","peerId":"p"}"#),
            NoticeAction::Read {
                peer_id: "p".into(),
                msg_id: None
            }
        );
        assert_eq!(
            from_json::<NoticeAction>(r#"{"action":"install_failed","peerId":"","text":"x"}"#),
            NoticeAction::InstallFailed {
                text: Some("x".into())
            }
        );
        assert_eq!(
            from_json::<ApkInstall>(r#""needs_permission""#),
            ApkInstall::NeedsPermission
        );
        assert_eq!(
            from_json::<NoticeAction>(r#"{"action":"open","peerId":""}"#),
            NoticeAction::Open {
                peer_id: String::new()
            }
        );
        let json = serde_json::to_value(AndroidNotice {
            kind: "message".into(),
            peer_id: "p".into(),
            msg_id: Some("m".into()),
            ..AndroidNotice::default()
        })
        .unwrap();
        assert_eq!(json["peerId"], "p");
        assert_eq!(json["msgId"], "m");
        assert!(json.get("replyHint").is_some());
    }

    #[test]
    fn tree_uris_of_device_storage_become_paths() {
        let path = |u: &str| tree_uri_path(u).map(|p| p.to_string_lossy().into_owned());
        let ext = "content://com.android.externalstorage.documents/tree/";
        assert_eq!(
            path(&format!("{ext}primary%3ADocuments%2FWork")).as_deref(),
            Some("/storage/emulated/0/Documents/Work")
        );
        assert_eq!(
            path(&format!("{ext}primary%3A")).as_deref(),
            Some("/storage/emulated/0")
        );
        // A document inside the tree still names the tree.
        assert_eq!(
            path(&format!(
                "{ext}primary%3AMusic/document/primary%3AMusic%2Fa.mp3"
            ))
            .as_deref(),
            Some("/storage/emulated/0/Music")
        );
        assert_eq!(
            path(&format!("{ext}1A2B-3C4D%3APhotos%20%C3%A9t%C3%A9")).as_deref(),
            Some("/storage/1A2B-3C4D/Photos \u{e9}t\u{e9}")
        );
        assert_eq!(
            path(&format!("{ext}home%3ANotes")).as_deref(),
            Some("/storage/emulated/0/Documents/Notes")
        );
        assert_eq!(
            path("content://com.android.providers.downloads.documents/tree/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2FX")
                .as_deref(),
            Some("/storage/emulated/0/Download/X")
        );
        assert_eq!(
            path("content://com.android.providers.downloads.documents/tree/downloads").as_deref(),
            Some("/storage/emulated/0/Download")
        );
    }

    #[test]
    fn other_tree_uris_have_no_path() {
        for u in [
            "content://com.google.android.apps.docs.storage/tree/acc%3D1%3Bdoc%3Droot",
            "content://com.android.externalstorage.documents/tree/primary%3A..%2Fx",
            "content://com.android.externalstorage.documents/tree/..%3Ax",
            "content://com.android.externalstorage.documents/document/primary%3AX",
            "content://com.android.providers.downloads.documents/tree/raw%3Arelative",
            "content://com.android.externalstorage.documents/tree/primary%3AX%00",
            "file:///sdcard",
            "",
        ] {
            assert_eq!(tree_uri_path(u), None, "{u}");
        }
    }

    fn from_json<T: serde::de::DeserializeOwned>(s: &str) -> T {
        serde_json::from_str(s).unwrap()
    }
}
