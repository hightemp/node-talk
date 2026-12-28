//! Tauri commands: thin typed adapters over `nodetalk_core::api::NodeTalk`.
//! No business logic lives here (docs/ARCHITECTURE.md §4).

use crate::state::AppState;
use nodetalk_core::api::{
    ApiError, ApiErrorKind, IdentityInfo, LegacyStatus, LocalJob, LocalRoot, RemoteEntry,
    RemoteListing, RemoteShare, ShareConfig, Thumbnail, UnreadCount,
};
use nodetalk_core::import::ImportReport;
use nodetalk_core::model::{
    Draft, Event, EventFilter, ExportFormat, LocalFile, Message, NetworkStatus, Transfer, Trust,
};
use nodetalk_core::peers::PeerView;
use serde::Serialize;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use tauri::State;

type Result<T> = std::result::Result<T, ApiError>;

/// Basic information about the running application.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
}

#[tauri::command]
#[specta::specta]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: nodetalk_core::VERSION.to_owned(),
        platform: std::env::consts::OS.to_owned(),
    }
}

#[tauri::command]
#[specta::specta]
pub fn identity(state: State<'_, AppState>) -> IdentityInfo {
    state.node.identity()
}

#[tauri::command]
#[specta::specta]
pub async fn set_display_name(state: State<'_, AppState>, name: String) -> Result<()> {
    state.node.set_display_name(&name).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_setting(state: State<'_, AppState>, key: String) -> Result<Option<String>> {
    state.node.setting(&key).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_setting(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<()> {
    state.node.set_setting(&key, &value).await?;
    // The theme background also colors Android's system bars (T-1106).
    if key == nodetalk_core::store::settings::UI_WINDOW_BG.name {
        crate::mobile::apply_bars(&app, &value);
    }
    Ok(())
}

// --------------------------------------------------------- shared folders

/// This device's shared folders (M15, PRD §5.4.1).
#[tauri::command]
#[specta::specta]
pub async fn shares(state: State<'_, AppState>) -> Result<Vec<ShareConfig>> {
    state.node.shares().await
}

/// Creates (empty id) or changes a shared folder.
#[tauri::command]
#[specta::specta]
pub async fn save_share(state: State<'_, AppState>, share: ShareConfig) -> Result<ShareConfig> {
    state.node.save_share(share).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_share(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.delete_share(&id).await
}

// ------------------------------------------------------- Files (T-1506)

#[tauri::command]
#[specta::specta]
pub fn local_roots(state: State<'_, AppState>) -> Vec<LocalRoot> {
    state.node.local_roots()
}

/// Whether the core may read shared storage by path (Android: "all files
/// access", T-1507); always on desktop.
#[tauri::command]
#[specta::specta]
pub fn storage_access(app: tauri::AppHandle<crate::AppRuntime>) -> bool {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    app.nodetalk_android().storage_access().unwrap_or(false)
}

/// Opens the system screen that grants storage access (Android).
#[tauri::command]
#[specta::specta]
pub async fn request_storage_access(app: tauri::AppHandle<crate::AppRuntime>) -> Result<()> {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    app.nodetalk_android()
        .request_storage_access()
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidState, e))
}

/// A folder to share, from the system picker (Android, T-1507): its path
/// on the device, `None` when cancelled, `invalid_input` for folders that
/// are not on the device's storage (cloud providers).
#[tauri::command]
#[specta::specta]
pub async fn pick_share_folder(app: tauri::AppHandle<crate::AppRuntime>) -> Result<Option<String>> {
    use tauri_plugin_nodetalk_android::{NodeTalkAndroidExt, tree_uri_path};
    let picker = app.clone();
    let uri = tauri::async_runtime::spawn_blocking(move || picker.nodetalk_android().pick_folder())
        .await
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidState, e))?;
    let Some(uri) = uri else {
        return Ok(None);
    };
    tree_uri_path(&uri)
        .map(|p| Some(p.to_string_lossy().into_owned()))
        .ok_or_else(|| {
            ApiError::new(
                ApiErrorKind::InvalidInput,
                format!("not on this device: {uri}"),
            )
        })
}

#[tauri::command]
#[specta::specta]
pub async fn local_ls(state: State<'_, AppState>, path: String) -> Result<Vec<RemoteEntry>> {
    state.node.local_ls(Path::new(&path)).await
}

/// Copies or moves a file or folder between two folders of this device
/// in the background (T-1510).
#[tauri::command]
#[specta::specta]
pub async fn local_copy(
    state: State<'_, AppState>,
    from: String,
    to_dir: String,
    conflict: String,
    remove_source: bool,
) -> Result<LocalJob> {
    state
        .node
        .local_copy(
            Path::new(&from),
            Path::new(&to_dir),
            &conflict,
            remove_source,
        )
        .await
}

#[tauri::command]
#[specta::specta]
pub fn local_jobs(state: State<'_, AppState>) -> Vec<LocalJob> {
    state.node.local_jobs()
}

#[tauri::command]
#[specta::specta]
pub fn cancel_local_job(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.cancel_local_job(&id)
}

/// A thumbnail of a picture on this device (T-1509).
#[tauri::command]
#[specta::specta]
pub async fn local_thumb(state: State<'_, AppState>, path: String) -> Result<Thumbnail> {
    state.node.local_thumb(Path::new(&path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn local_mkdir(state: State<'_, AppState>, path: String) -> Result<()> {
    state.node.local_mkdir(Path::new(&path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn local_rename(state: State<'_, AppState>, from: String, to: String) -> Result<()> {
    state
        .node
        .local_rename(Path::new(&from), Path::new(&to))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn local_delete(state: State<'_, AppState>, path: String) -> Result<()> {
    state.node.local_delete(Path::new(&path)).await
}

#[tauri::command]
#[specta::specta]
pub async fn remote_shares(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<Vec<RemoteShare>> {
    state.node.remote_shares(&peer_id).await
}

/// A thumbnail of a picture in a peer's share (T-1509).
#[tauri::command]
#[specta::specta]
pub async fn remote_thumb(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
) -> Result<Thumbnail> {
    state.node.remote_thumb(&peer_id, &share, &path).await
}

#[tauri::command]
#[specta::specta]
pub async fn remote_ls(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
    offset: u32,
) -> Result<RemoteListing> {
    state
        .node
        .remote_ls(&peer_id, &share, &path, u64::from(offset))
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn remote_mkdir(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
) -> Result<()> {
    state.node.remote_mkdir(&peer_id, &share, &path).await
}

#[tauri::command]
#[specta::specta]
pub async fn remote_rename(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
    to: String,
) -> Result<()> {
    state
        .node
        .remote_rename(&peer_id, &share, &path, &to, false)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn remote_delete(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
) -> Result<()> {
    state.node.remote_delete(&peer_id, &share, &path).await
}

/// A file or folder of a peer's share into the local folder `dest_dir`.
#[tauri::command]
#[specta::specta]
pub async fn remote_download(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    path: String,
    dir: bool,
    dest_dir: String,
    conflict: String,
) -> Result<Vec<Transfer>> {
    let dest = Path::new(&dest_dir);
    if dir {
        return state
            .node
            .remote_download_dir(&peer_id, &share, &path, dest, &conflict)
            .await;
    }
    let name = path.rsplit('/').next().unwrap_or(&path);
    let t = state
        .node
        .remote_download(&peer_id, &share, &path, &dest.join(name), &conflict)
        .await?;
    Ok(vec![t])
}

/// A local file or folder into the folder `dest` of a peer's share.
#[tauri::command]
#[specta::specta]
pub async fn remote_upload(
    state: State<'_, AppState>,
    peer_id: String,
    share: String,
    dest: String,
    src: String,
    conflict: String,
) -> Result<Vec<Transfer>> {
    let src = Path::new(&src);
    if src.is_dir() {
        return state
            .node
            .remote_upload_dir(&peer_id, &share, &dest, src, &conflict)
            .await;
    }
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let target = if dest.is_empty() {
        name
    } else {
        format!("{dest}/{name}")
    };
    let t = state
        .node
        .remote_upload(&peer_id, &share, &target, src, &conflict)
        .await?;
    Ok(vec![t])
}

/// A file or folder from one peer's share into a folder of another's,
/// through this device.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn remote_copy(
    state: State<'_, AppState>,
    from_peer: String,
    from_share: String,
    from_path: String,
    dir: bool,
    to_peer: String,
    to_share: String,
    to_dir: String,
    conflict: String,
) -> Result<Vec<Transfer>> {
    let from = (from_peer.as_str(), from_share.as_str(), from_path.as_str());
    if dir {
        let to = (to_peer.as_str(), to_share.as_str(), to_dir.as_str());
        return state.node.remote_copy_dir(from, to, &conflict).await;
    }
    let name = from_path.rsplit('/').next().unwrap_or(&from_path);
    let target = if to_dir.is_empty() {
        name.to_owned()
    } else {
        format!("{to_dir}/{name}")
    };
    let to = (to_peer.as_str(), to_share.as_str(), target.as_str());
    Ok(vec![state.node.remote_copy(from, to, &conflict).await?])
}

// ------------------------------------------------------------------ peers

#[tauri::command]
#[specta::specta]
pub async fn peers(state: State<'_, AppState>) -> Result<Vec<PeerView>> {
    state.node.peers().await
}

#[tauri::command]
#[specta::specta]
pub async fn unread_counts(state: State<'_, AppState>) -> Result<Vec<UnreadCount>> {
    state.node.unread_by_peer().await
}

#[tauri::command]
#[specta::specta]
pub async fn set_trust(state: State<'_, AppState>, peer_id: String, trust: Trust) -> Result<()> {
    state.node.set_trust(&peer_id, trust).await
}

#[tauri::command]
#[specta::specta]
pub async fn rename_peer(
    state: State<'_, AppState>,
    peer_id: String,
    name: Option<String>,
) -> Result<()> {
    state.node.rename_peer(&peer_id, name).await
}

/// Pin to the top of the list / mute notifications (T-801).
#[tauri::command]
#[specta::specta]
pub async fn set_peer_flags(
    state: State<'_, AppState>,
    peer_id: String,
    pinned: bool,
    muted: bool,
) -> Result<()> {
    state.node.set_peer_flags(&peer_id, pinned, muted).await
}

/// Lets a peer known with a key connect without encryption (FR-I7).
#[tauri::command]
#[specta::specta]
pub async fn set_allow_downgrade(
    state: State<'_, AppState>,
    peer_id: String,
    allow: bool,
) -> Result<()> {
    state.node.set_allow_downgrade(&peer_id, allow).await
}

/// Forgets a peer with its history; files on disk stay.
#[tauri::command]
#[specta::specta]
pub async fn remove_peer(state: State<'_, AppState>, peer_id: String) -> Result<()> {
    state.node.remove_peer(&peer_id).await
}

/// The peer's safety code, `null` while its key is unknown (v1 peers).
#[tauri::command]
#[specta::specta]
pub async fn peer_safety_code(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<Option<String>> {
    state.node.peer_safety_code(&peer_id).await
}

/// Manual add by address, e.g. `192.168.1.20:45823` (FR-D6).
#[tauri::command]
#[specta::specta]
pub async fn connect_manual(state: State<'_, AppState>, address: String) -> Result<PeerView> {
    let addr: SocketAddr = address.trim().parse().map_err(|_| {
        ApiError::new(
            ApiErrorKind::InvalidInput,
            format!("not an address: {address}"),
        )
    })?;
    state.node.connect_manual(addr).await
}

// ------------------------------------------------------------------- chat

#[tauri::command]
#[specta::specta]
pub async fn messages(
    state: State<'_, AppState>,
    peer_id: String,
    before: Option<String>,
    limit: u32,
) -> Result<Vec<Message>> {
    state
        .node
        .messages(&peer_id, before.as_deref(), limit)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn search(
    state: State<'_, AppState>,
    peer_id: Option<String>,
    query: String,
    limit: u32,
) -> Result<Vec<Message>> {
    state.node.search(peer_id.as_deref(), &query, limit).await
}

#[tauri::command]
#[specta::specta]
pub async fn send_text(
    state: State<'_, AppState>,
    peer_id: String,
    body: String,
    reply_to: Option<String>,
) -> Result<Message> {
    state
        .node
        .send_reply(&peer_id, &body, reply_to.as_deref())
        .await
}

/// Edits your own text message (T-906).
#[tauri::command]
#[specta::specta]
pub async fn edit_message(
    state: State<'_, AppState>,
    msg_id: String,
    body: String,
) -> Result<Message> {
    state.node.edit_message(&msg_id, &body).await
}

/// Adds or removes your reaction (T-907).
#[tauri::command]
#[specta::specta]
pub async fn react(
    state: State<'_, AppState>,
    msg_id: String,
    emoji: String,
    add: bool,
) -> Result<Message> {
    state.node.react(&msg_id, &emoji, add).await
}

/// Deletes a message for this device, or your own for everyone.
#[tauri::command]
#[specta::specta]
pub async fn delete_message(
    state: State<'_, AppState>,
    msg_id: String,
    everyone: bool,
) -> Result<()> {
    state.node.delete_message(&msg_id, everyone).await
}

/// Unsent text of a chat (FR-C11).
#[tauri::command]
#[specta::specta]
pub async fn draft(state: State<'_, AppState>, peer_id: String) -> Result<Option<Draft>> {
    state.node.draft(&peer_id).await
}

/// Saves the unsent text; empty removes the draft.
#[tauri::command]
#[specta::specta]
pub async fn save_draft(
    state: State<'_, AppState>,
    peer_id: String,
    body: String,
    reply_to: Option<String>,
) -> Result<()> {
    state.node.save_draft(&peer_id, &body, reply_to).await
}

#[tauri::command]
#[specta::specta]
pub async fn mark_read(state: State<'_, AppState>, peer_id: String, msg_id: String) -> Result<()> {
    state.node.mark_read(&peer_id, &msg_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_typing(state: State<'_, AppState>, peer_id: String, active: bool) -> Result<()> {
    state.node.set_typing(&peer_id, active).await
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_queued(state: State<'_, AppState>, msg_id: String) -> Result<bool> {
    state.node.cancel_queued(&msg_id).await
}

// -------------------------------------------------------------- transfers

#[tauri::command]
#[specta::specta]
pub async fn send_file(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    peer_id: String,
    path: String,
) -> Result<Transfer> {
    let path = local_path(&app, &path)?.path;
    state.node.send_file(&peer_id, Path::new(&path)).await
}

/// A picked file as a path the core can read: Android pickers return
/// `content://` documents, which are copied into the cache (T-1104).
fn local_path(app: &tauri::AppHandle<crate::AppRuntime>, path: &str) -> Result<LocalFile> {
    use tauri_plugin_nodetalk_android::{NodeTalkAndroidExt, is_content_uri};
    if !is_content_uri(path) {
        return Ok(LocalFile {
            path: path.to_owned(),
            name: String::new(),
            size: 0,
        });
    }
    let f = app
        .nodetalk_android()
        .import_uri(path)
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
    Ok(LocalFile {
        path: f.path,
        name: f.name,
        size: f.size,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn accept_file(
    state: State<'_, AppState>,
    id: String,
    dir: Option<String>,
) -> Result<Transfer> {
    state.node.accept_file(&id, dir.map(PathBuf::from)).await
}

#[tauri::command]
#[specta::specta]
pub async fn reject_file(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.reject_file(&id).await
}

#[tauri::command]
#[specta::specta]
pub async fn pause_transfer(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.pause_transfer(&id).await
}

#[tauri::command]
#[specta::specta]
pub async fn resume_transfer(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.resume_transfer(&id).await
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_transfer(state: State<'_, AppState>, id: String) -> Result<()> {
    state.node.cancel_transfer(&id).await
}

#[tauri::command]
#[specta::specta]
pub async fn active_transfers(state: State<'_, AppState>) -> Result<Vec<Transfer>> {
    state.node.active_transfers().await
}

#[tauri::command]
#[specta::specta]
pub async fn peer_transfers(state: State<'_, AppState>, peer_id: String) -> Result<Vec<Transfer>> {
    state.node.peer_transfers(&peer_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn recent_transfers(state: State<'_, AppState>, limit: u32) -> Result<Vec<Transfer>> {
    state.node.recent_transfers(limit).await
}

/// Hides finished transfers from the transfers screen (all when `ids` is
/// null); returns how many were hidden.
#[tauri::command]
#[specta::specta]
pub async fn clear_transfers(state: State<'_, AppState>, ids: Option<Vec<String>>) -> Result<u32> {
    state.node.clear_transfers(ids).await
}

/// Saves pasted clipboard data as a file to send (T-806).
#[tauri::command]
#[specta::specta]
pub async fn stage_file(state: State<'_, AppState>, name: String, data: Vec<u8>) -> Result<String> {
    let path = state.node.stage_file(&name, &data).await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Names and sizes of dropped or picked files for the pre-send preview.
#[tauri::command]
#[specta::specta]
pub async fn local_files(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<LocalFile>> {
    // Unreadable content URIs are skipped like missing files.
    let paths: Vec<PathBuf> = paths
        .iter()
        .filter_map(|p| local_path(&app, p).ok())
        .map(|f| PathBuf::from(f.path))
        .collect();
    Ok(state.node.local_files(&paths).await)
}

/// Discovery state, listening port, own addresses and downloads folder
/// health (empty and error states, T-814).
#[tauri::command]
#[specta::specta]
pub async fn network_status(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
) -> Result<NetworkStatus> {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    let mut status = state.node.network_status().await?;
    if cfg!(target_os = "android") {
        status.local_network = app.nodetalk_android().network_state().ok().map(|n| n.local);
    }
    Ok(status)
}

/// What Android may restrict (T-1102): notifications and background work.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct DeviceStatus {
    /// `granted`, `denied` or `prompt`.
    pub notifications: String,
    /// Exempt from battery optimization (always true off Android).
    pub battery_exempt: bool,
}

fn permission_name(p: tauri::plugin::PermissionState) -> String {
    use tauri::plugin::PermissionState as P;
    match p {
        P::Granted => "granted",
        P::Denied => "denied",
        _ => "prompt",
    }
    .to_owned()
}

#[tauri::command]
#[specta::specta]
pub async fn device_status(app: tauri::AppHandle<crate::AppRuntime>) -> Result<DeviceStatus> {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    use tauri_plugin_notification::NotificationExt;
    let notifications = app
        .notification()
        .permission_state()
        .map_or_else(|_| "prompt".to_owned(), permission_name);
    let battery_exempt = app
        .nodetalk_android()
        .battery_state()
        .map_or(true, |b| b.ignoring_optimizations);
    Ok(DeviceStatus {
        notifications,
        battery_exempt,
    })
}

/// Asks for the notification permission (Android 13+); returns the result.
#[tauri::command]
#[specta::specta]
pub async fn request_notifications(app: tauri::AppHandle<crate::AppRuntime>) -> Result<String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .request_permission()
        .map(permission_name)
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidState, e))
}

/// Turns the Android foreground service on or off (T-1103); stored as the
/// `android.foreground_service` setting. No effect on desktop.
#[tauri::command]
#[specta::specta]
pub async fn set_foreground_service(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    on: bool,
) -> Result<()> {
    state
        .node
        .set_setting(crate::service::SETTING, if on { "1" } else { "0" })
        .await?;
    #[cfg(mobile)]
    crate::service::apply(&app, &state).await;
    #[cfg(not(mobile))]
    let _ = app;
    Ok(())
}

/// Opens Android's "allow in background" dialog.
#[tauri::command]
#[specta::specta]
pub async fn request_battery_exemption(app: tauri::AppHandle<crate::AppRuntime>) -> Result<()> {
    use tauri_plugin_nodetalk_android::NodeTalkAndroidExt;
    app.nodetalk_android()
        .request_battery_exemption()
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidState, e))
}

/// A NodeTalk 0.1.x database on this device and the last import (T-1002).
#[tauri::command]
#[specta::specta]
pub async fn legacy_status(state: State<'_, AppState>) -> Result<LegacyStatus> {
    state.node.legacy_status().await
}

/// Imports 0.1.x data (`path`, else the database found); running it
/// again adds nothing. `adopt_identity` takes the old identity from the
/// next start on.
#[tauri::command]
#[specta::specta]
pub async fn import_legacy(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    path: Option<String>,
    adopt_identity: bool,
) -> Result<ImportReport> {
    // Android's picker returns a content:// document: copy it first.
    let path = path
        .map(|p| local_path(&app, &p).map(|f| f.path))
        .transpose()?;
    state.node.import_legacy(path, adopt_identity).await
}

// ---------------------------------------------------------------- updates

/// Settings → Updates state (T-1203, T-1210).
#[tauri::command]
#[specta::specta]
pub async fn update_status(state: State<'_, AppState>) -> Result<nodetalk_core::api::UpdateStatus> {
    state.node.update_status().await
}

/// "Check now": the offer, if any (also sent as an `update_available` event).
#[tauri::command]
#[specta::specta]
pub async fn check_updates(
    state: State<'_, AppState>,
) -> Result<Option<nodetalk_core::update::UpdateOffer>> {
    state.node.check_updates().await
}

#[tauri::command]
#[specta::specta]
pub async fn skip_update(state: State<'_, AppState>, version: String) -> Result<()> {
    state.node.skip_update(&version).await
}

/// The version this start updated from, once per update ("What's new").
#[tauri::command]
#[specta::specta]
pub fn updated_from(app: tauri::AppHandle<crate::AppRuntime>) -> Option<String> {
    use tauri::Manager;
    app.try_state::<crate::updates::UpdatedFrom>()?.0.clone()
}

/// How this installation updates (T-1207): in place, by link, or Android.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct InstallInfo {
    pub kind: crate::updates::InstallKind,
    /// For `link`: where to download by hand.
    pub download_page: String,
}

#[tauri::command]
#[specta::specta]
pub fn update_install_info() -> InstallInfo {
    InstallInfo {
        kind: crate::updates::current_kind(),
        download_page: crate::updates::DOWNLOAD_PAGE.to_owned(),
    }
}

/// What `install_update` did.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct InstallOutcome {
    /// The update is being installed; the app restarts.
    pub started: bool,
    /// Not now, and why (transfers running).
    pub blocked: Option<crate::updates::InstallBlock>,
    /// It will install when the app quits.
    pub on_quit: bool,
}

/// Installs the offered update now (FR-UP8: never during transfers), or
/// on quit when `on_quit` is set.
#[tauri::command]
#[specta::specta]
pub async fn install_update(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    on_quit: bool,
) -> Result<InstallOutcome> {
    use tauri::Manager;
    if on_quit {
        if let Some(p) = app.try_state::<crate::updates::PendingInstall>() {
            p.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        return Ok(InstallOutcome {
            started: false,
            blocked: None,
            on_quit: true,
        });
    }
    let active = state.node.active_transfers().await?.len();
    if let Some(block) = crate::updates::blocked(active) {
        return Ok(InstallOutcome {
            started: false,
            blocked: Some(block),
            on_quit: false,
        });
    }
    #[cfg(all(desktop, not(test)))]
    {
        let started = crate::updates::download_and_install(&app, &state.node).await?;
        if started {
            app.restart();
        }
        Ok(InstallOutcome {
            started,
            blocked: None,
            on_quit: false,
        })
    }
    #[cfg(mobile)]
    {
        // FR-UP7: verified download, then the system installer.
        use tauri_plugin_nodetalk_android::{ApkInstall, NodeTalkAndroidExt};
        let apk = state.node.download_android_update().await?;
        let result = app
            .nodetalk_android()
            .install_apk(&apk)
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        Ok(InstallOutcome {
            started: result == ApkInstall::Started,
            blocked: (result == ApkInstall::NeedsPermission)
                .then_some(crate::updates::InstallBlock::NeedsPermission),
            on_quit: false,
        })
    }
    #[cfg(all(desktop, test))]
    {
        let _ = app;
        Err(ApiError::new(
            ApiErrorKind::InvalidState,
            "no installs in tests",
        ))
    }
}

/// "Install update from file…" (T-1209, FR-UP9): a `.ntupdate` package,
/// checked like a download (signature, version), installed offline.
#[tauri::command]
#[specta::specta]
pub async fn install_update_file(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    path: String,
) -> Result<InstallOutcome> {
    let active = state.node.active_transfers().await?.len();
    if let Some(block) = crate::updates::blocked(active) {
        return Ok(InstallOutcome {
            started: false,
            blocked: Some(block),
            on_quit: false,
        });
    }
    let file = local_path(&app, &path)?.path;
    #[cfg(mobile)]
    {
        use tauri_plugin_nodetalk_android::{ApkInstall, NodeTalkAndroidExt};
        let local = state.node.open_update_package(file.into(), None).await?;
        let result = app
            .nodetalk_android()
            .install_apk(&local.artifact)
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
        Ok(InstallOutcome {
            started: result == ApkInstall::Started,
            blocked: (result == ApkInstall::NeedsPermission)
                .then_some(crate::updates::InstallBlock::NeedsPermission),
            on_quit: false,
        })
    }
    #[cfg(all(desktop, not(test)))]
    {
        if crate::updates::current_kind() != crate::updates::InstallKind::SelfUpdate {
            return Err(ApiError::new(
                ApiErrorKind::InvalidState,
                "this installation is updated by its package manager",
            ));
        }
        let target = (
            crate::updates::tauri_target(),
            crate::updates::bundle_installer(),
        );
        let local = state
            .node
            .open_update_package(file.into(), Some(target))
            .await?;
        crate::updates::install_local(&state.node, &local.artifact).await?;
        if cfg!(windows) {
            // The installer replaces the files and starts the new version.
            app.exit(0);
        } else {
            app.restart();
        }
        Ok(InstallOutcome {
            started: true,
            blocked: None,
            on_quit: false,
        })
    }
    #[cfg(all(desktop, test))]
    {
        let _ = (app, file);
        Err(ApiError::new(
            ApiErrorKind::InvalidState,
            "no installs in tests",
        ))
    }
}

/// Copies a finished file to a path picked in the native save dialog.
#[tauri::command]
#[specta::specta]
pub async fn save_transfer_as(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    id: String,
    dest: String,
) -> Result<()> {
    use tauri_plugin_nodetalk_android::{NodeTalkAndroidExt, is_content_uri};
    if is_content_uri(&dest) {
        // Android "save as" picks a document, not a path (T-1104).
        let src = transfer_path(&state, &id).await?;
        return app
            .nodetalk_android()
            .copy_to_uri(&src, &dest)
            .map_err(|e| ApiError::new(ApiErrorKind::Io, e));
    }
    state.node.save_transfer_as(&id, Path::new(&dest)).await
}

// ----------------------------------------------------------------- events

#[tauri::command]
#[specta::specta]
pub async fn events(state: State<'_, AppState>, limit: u32) -> Result<Vec<Event>> {
    state.node.events(limit).await
}

#[tauri::command]
#[specta::specta]
pub async fn filtered_events(
    state: State<'_, AppState>,
    filter: EventFilter,
    limit: u32,
) -> Result<Vec<Event>> {
    state.node.filtered_events(&filter, limit).await
}

/// Writes the matching events to a file picked in the save dialog.
#[tauri::command]
#[specta::specta]
pub async fn export_events(
    state: State<'_, AppState>,
    dest: String,
    format: ExportFormat,
    filter: EventFilter,
) -> Result<u32> {
    state
        .node
        .export_events(Path::new(&dest), format, filter)
        .await
}

// ----------------------------------------------------------------- window

use crate::window::{self, TitlebarInfo, TitlebarMode};
use nodetalk_core::store::settings as keys;

async fn titlebar_info_for(state: &AppState, mode: Option<TitlebarMode>) -> Result<TitlebarInfo> {
    let mode = match mode {
        Some(m) => m,
        None => TitlebarMode::parse(
            &state
                .node
                .setting(keys::UI_TITLEBAR.name)
                .await?
                .unwrap_or_default(),
        ),
    };
    let os = std::env::consts::OS;
    Ok(TitlebarInfo {
        mode,
        custom: window::resolve_custom(mode, os, window::current_tiling()),
        platform: os.to_owned(),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn titlebar_info(state: State<'_, AppState>) -> Result<TitlebarInfo> {
    titlebar_info_for(&state, None).await
}

/// Switches between the custom and the system titlebar at runtime.
#[tauri::command]
#[specta::specta]
pub async fn set_titlebar_mode(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow<crate::AppRuntime>,
    mode: TitlebarMode,
) -> Result<TitlebarInfo> {
    state
        .node
        .set_setting(keys::UI_TITLEBAR.name, mode.as_str())
        .await?;
    let info = titlebar_info_for(&state, Some(mode)).await?;
    window::apply_titlebar(&window, info.custom);
    Ok(info)
}

/// Remembers and applies the theme background (`#rrggbb`) so the window
/// never flashes another colour on start or resize.
#[tauri::command]
#[specta::specta]
pub async fn set_window_background(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow<crate::AppRuntime>,
    color: String,
) -> Result<()> {
    if window::parse_hex_color(&color).is_none() {
        return Err(ApiError::new(
            ApiErrorKind::InvalidInput,
            format!("not a #rrggbb colour: {color}"),
        ));
    }
    state
        .node
        .set_setting(keys::UI_WINDOW_BG.name, &color)
        .await?;
    window::apply_background(&window, &color);
    Ok(())
}

/// Called by the UI after its first paint: shows the hidden window.
#[tauri::command]
#[specta::specta]
pub fn window_ready(window: tauri::WebviewWindow<crate::AppRuntime>) {
    use tauri::Manager;
    if let Some(ms) = crate::startup::first_ready() {
        tracing::info!("startup: window ready after {ms} ms");
    }
    let hidden = window
        .try_state::<crate::window::StartupFlags>()
        .is_some_and(|f| f.start_hidden);
    if !hidden {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// -------------------------------------------------------------- autostart

#[cfg_attr(any(not(desktop), test), allow(dead_code))]
fn autostart_error(e: impl ToString) -> ApiError {
    ApiError::new(ApiErrorKind::Io, e)
}

/// Whether NodeTalk starts with the OS (desktop only; `false` on mobile).
#[tauri::command]
#[specta::specta]
pub fn autostart_enabled(app: tauri::AppHandle<crate::AppRuntime>) -> Result<bool> {
    #[cfg(all(desktop, not(test)))]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().map_err(autostart_error)
    }
    #[cfg(any(not(desktop), test))]
    {
        let _ = app;
        Ok(false)
    }
}

#[tauri::command]
#[specta::specta]
pub fn set_autostart(app: tauri::AppHandle<crate::AppRuntime>, enabled: bool) -> Result<()> {
    #[cfg(all(desktop, not(test)))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let launcher = app.autolaunch();
        if enabled {
            launcher.enable()
        } else {
            launcher.disable()
        }
        .map_err(autostart_error)
    }
    #[cfg(any(not(desktop), test))]
    {
        let _ = (app, enabled);
        Ok(())
    }
}

// --------------------------------------------------------------- external

async fn transfer_path(state: &AppState, id: &str) -> Result<PathBuf> {
    // Partial downloads are never opened; outgoing files are their source.
    state.node.finished_file(id).await
}

/// Base64 JPEG thumbnail of a transfer, if any (T-909).
#[tauri::command]
#[specta::specta]
pub async fn transfer_thumb(state: State<'_, AppState>, id: String) -> Result<Option<String>> {
    state.node.transfer_thumb(&id).await
}

/// Path of a finished picture for the image viewer. Only this one file is
/// added to the asset protocol scope (it starts empty), so the WebView can
/// load it with `convertFileSrc` without broad file access.
#[tauri::command]
#[specta::specta]
pub async fn transfer_image(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    id: String,
) -> Result<String> {
    use tauri::Manager;
    let path = state.node.image_file(&id).await?;
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|e| ApiError::new(ApiErrorKind::Io, e))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Opens a transferred file with its default application. Only files of
/// known transfers can be opened, never arbitrary paths from the UI.
#[tauri::command]
#[specta::specta]
pub async fn open_transfer(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    id: String,
) -> Result<()> {
    let path = transfer_path(&state, &id).await?;
    crate::platform::open_path(&app, &path).map_err(|e| ApiError::new(ApiErrorKind::Io, e))
}

/// Shows a transferred file in the system file manager.
#[tauri::command]
#[specta::specta]
pub async fn reveal_transfer(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    id: String,
) -> Result<()> {
    let path = transfer_path(&state, &id).await?;
    crate::platform::reveal_path(&app, &path).map_err(|e| ApiError::new(ApiErrorKind::Io, e))
}

/// Opens an http(s)/mailto link from a message in the default handler.
#[tauri::command]
#[specta::specta]
pub fn open_url(app: tauri::AppHandle<crate::AppRuntime>, url: String) -> Result<()> {
    let url = crate::external::validate_external_url(&url)
        .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))?;
    crate::platform::open_url(&app, url.as_str()).map_err(|e| ApiError::new(ApiErrorKind::Io, e))
}

// ----------------------------------------------------------------- locale

/// Saves the UI language (`en`, `ru`, `system`) and relocalizes the
/// native parts (tray menu, tooltip, macOS menu bar) immediately.
#[tauri::command]
#[specta::specta]
pub async fn set_language(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    preference: String,
) -> Result<()> {
    let known = preference == "system" || crate::i18n::supported().contains(&preference.as_str());
    if !known {
        return Err(ApiError::new(
            ApiErrorKind::InvalidInput,
            format!("unsupported language {preference}"),
        ));
    }
    state.node.set_setting("i18n.language", &preference).await?;
    #[cfg(all(desktop, not(test)))]
    crate::tray::refresh(&app, &state).await;
    #[cfg(all(target_os = "macos", not(test)))]
    if let Err(e) = crate::app_menu::apply(&app, crate::i18n::locale(&state).await) {
        tracing::warn!("menu bar: {e}");
    }
    #[cfg(any(not(desktop), test))]
    let _ = app;
    Ok(())
}

/// Do-not-disturb from the UI: persists and refreshes the tray icon.
#[tauri::command]
#[specta::specta]
pub async fn set_dnd(
    app: tauri::AppHandle<crate::AppRuntime>,
    state: State<'_, AppState>,
    on: bool,
) -> Result<()> {
    state
        .node
        .set_setting(keys::NOTIFICATIONS_DND.name, if on { "1" } else { "0" })
        .await?;
    #[cfg(all(desktop, not(test)))]
    crate::tray::refresh(&app, &state).await;
    #[cfg(any(not(desktop), test))]
    let _ = app;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{AppState, specta_builder};
    use tauri::Manager;
    use tauri::test::{
        INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
    };
    use tauri::webview::InvokeRequest;

    fn app(dir: &std::path::Path) -> (tauri::App<MockRuntime>, tauri::WebviewWindow<MockRuntime>) {
        let app = mock_builder()
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_nodetalk_android::init())
            .invoke_handler(specta_builder().invoke_handler())
            .build(mock_context(noop_assets()))
            .expect("mock app");
        let state = tauri::async_runtime::block_on(AppState::start(
            &dir.join("data"),
            dir.join("dl"),
            false,
            Vec::new(),
            None,
        ))
        .expect("core starts");
        app.manage(state);
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("window");
        (app, window)
    }

    fn invoke(
        window: &tauri::WebviewWindow<MockRuntime>,
        cmd: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, serde_json::Value> {
        get_ipc_response(
            window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: window.url().expect("webview url"),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|b| b.deserialize::<serde_json::Value>().unwrap())
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn commands_reach_the_core_through_ipc() {
        let dir = temp("nt-app-ipc");
        let (_app, w) = app(&dir);
        let info = invoke(&w, "app_info", serde_json::json!({})).unwrap();
        assert_eq!(info["version"], nodetalk_core::VERSION);
        let id = invoke(&w, "identity", serde_json::json!({})).unwrap();
        assert_eq!(id["safety_code"].as_str().unwrap().split(' ').count(), 12);
        invoke(
            &w,
            "set_display_name",
            serde_json::json!({ "name": "Desk" }),
        )
        .unwrap();
        assert_eq!(
            invoke(
                &w,
                "get_setting",
                serde_json::json!({ "key": "display_name" })
            )
            .unwrap(),
            "Desk"
        );
        assert_eq!(
            invoke(&w, "peers", serde_json::json!({})).unwrap(),
            serde_json::json!([])
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn errors_arrive_as_api_errors() {
        let dir = temp("nt-app-err");
        let (_app, w) = app(&dir);
        let err = invoke(
            &w,
            "send_text",
            serde_json::json!({ "peerId": "nobody", "body": "hi", "replyTo": null }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "not_trusted");
        let err = invoke(
            &w,
            "connect_manual",
            serde_json::json!({ "address": "not-an-address" }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "invalid_input");
        let err = invoke(
            &w,
            "set_trust",
            serde_json::json!({ "peerId": "x", "trust": "trusted" }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "not_found");
        for (cmd, body) in [
            (
                "set_peer_flags",
                serde_json::json!({ "peerId": "x", "pinned": true, "muted": false }),
            ),
            ("remove_peer", serde_json::json!({ "peerId": "x" })),
            ("peer_safety_code", serde_json::json!({ "peerId": "x" })),
            (
                "set_allow_downgrade",
                serde_json::json!({ "peerId": "x", "allow": true }),
            ),
            (
                "edit_message",
                serde_json::json!({ "msgId": "x", "body": "y" }),
            ),
            (
                "delete_message",
                serde_json::json!({ "msgId": "x", "everyone": false }),
            ),
            (
                "react",
                serde_json::json!({ "msgId": "x", "emoji": "👍", "add": true }),
            ),
            ("transfer_image", serde_json::json!({ "id": "x" })),
        ] {
            let err = invoke(&w, cmd, body).unwrap_err();
            assert_eq!(err["kind"], "not_found", "{cmd}");
        }
        assert_eq!(
            invoke(&w, "draft", serde_json::json!({ "peerId": "x" })).unwrap(),
            serde_json::Value::Null
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn titlebar_mode_is_persisted_and_resolved() {
        let dir = temp("nt-app-titlebar");
        let (_app, w) = app(&dir);
        let info = invoke(&w, "titlebar_info", serde_json::json!({})).unwrap();
        assert_eq!(info["mode"], "auto");
        assert_eq!(info["platform"], std::env::consts::OS);
        let info = invoke(
            &w,
            "set_titlebar_mode",
            serde_json::json!({ "mode": "system" }),
        )
        .unwrap();
        assert_eq!(
            (info["mode"].as_str(), info["custom"].as_bool()),
            (Some("system"), Some(false))
        );
        assert_eq!(
            invoke(
                &w,
                "get_setting",
                serde_json::json!({ "key": "ui.titlebar" })
            )
            .unwrap(),
            "system"
        );
        invoke(
            &w,
            "set_window_background",
            serde_json::json!({ "color": "#202124" }),
        )
        .unwrap();
        let err = invoke(
            &w,
            "set_window_background",
            serde_json::json!({ "color": "red" }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "invalid_input");
        invoke(&w, "window_ready", serde_json::json!({})).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn external_commands_validate_before_opening() {
        let dir = temp("nt-app-external");
        let (_app, w) = app(&dir);
        let err = invoke(
            &w,
            "open_url",
            serde_json::json!({ "url": "file:///etc/passwd" }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "invalid_input");
        let err = invoke(&w, "open_transfer", serde_json::json!({ "id": "nope" })).unwrap_err();
        assert_eq!(err["kind"], "not_found");
        let err = invoke(&w, "reveal_transfer", serde_json::json!({ "id": "nope" })).unwrap_err();
        assert_eq!(err["kind"], "not_found");
        let err = invoke(
            &w,
            "save_transfer_as",
            serde_json::json!({ "id": "nope", "dest": dir.join("x").to_str() }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "not_found");
        assert_eq!(
            invoke(&w, "peer_transfers", serde_json::json!({ "peerId": "x" })).unwrap(),
            serde_json::json!([])
        );
        assert_eq!(
            invoke(&w, "recent_transfers", serde_json::json!({ "limit": 10 })).unwrap(),
            serde_json::json!([])
        );
        assert_eq!(
            invoke(&w, "clear_transfers", serde_json::json!({ "ids": null })).unwrap(),
            0
        );
        let out = dir.join("events.csv");
        assert_eq!(
            invoke(
                &w,
                "export_events",
                serde_json::json!({
                    "dest": out.to_str(),
                    "format": "csv",
                    "filter": { "kind": null, "peer_id": null, "level": "error" }
                }),
            )
            .unwrap(),
            0
        );
        assert!(
            std::fs::read_to_string(&out)
                .unwrap()
                .starts_with("time,level")
        );
        assert_eq!(
            invoke(
                &w,
                "filtered_events",
                serde_json::json!({ "filter": { "kind": "peer_lost", "peer_id": null, "level": null }, "limit": 5 }),
            )
            .unwrap(),
            serde_json::json!([])
        );
        let staged = invoke(
            &w,
            "stage_file",
            serde_json::json!({ "name": "clip.png", "data": [1, 2, 3] }),
        )
        .unwrap();
        let net = invoke(&w, "network_status", serde_json::json!({})).unwrap();
        assert_eq!(net["discovery"]["state"], "disabled");
        assert_eq!(net["downloads_writable"], true);
        // T-1102: desktop knows no Wi-Fi state and has no battery limits.
        assert_eq!(net["local_network"], serde_json::Value::Null);
        let device = invoke(&w, "device_status", serde_json::json!({})).unwrap();
        assert_eq!(device["battery_exempt"], true);
        assert!(device["notifications"].is_string());
        // T-1002: no 0.1.x data in a test run; importing nothing fails.
        let legacy = invoke(&w, "legacy_status", serde_json::json!({})).unwrap();
        assert_eq!(legacy, serde_json::json!({ "found": null, "last": null }));
        assert!(
            invoke(
                &w,
                "import_legacy",
                serde_json::json!({ "path": null, "adoptIdentity": false })
            )
            .is_err()
        );
        let listed = invoke(&w, "local_files", serde_json::json!({ "paths": [staged] })).unwrap();
        assert_eq!(listed[0]["name"], "clip.png");
        assert_eq!(listed[0]["size"], 3);
        invoke(
            &w,
            "open_url",
            serde_json::json!({ "url": "https://example.org" }),
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn language_is_validated_and_saved() {
        let dir = temp("nt-app-lang");
        let (_app, w) = app(&dir);
        invoke(
            &w,
            "set_language",
            serde_json::json!({ "preference": "ru" }),
        )
        .unwrap();
        assert_eq!(
            invoke(
                &w,
                "get_setting",
                serde_json::json!({ "key": "i18n.language" })
            )
            .unwrap(),
            "ru"
        );
        let err = invoke(
            &w,
            "set_language",
            serde_json::json!({ "preference": "klingon" }),
        )
        .unwrap_err();
        assert_eq!(err["kind"], "invalid_input");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dnd_is_saved() {
        let dir = temp("nt-app-dnd");
        let (_app, w) = app(&dir);
        invoke(&w, "set_dnd", serde_json::json!({ "on": true })).unwrap();
        assert_eq!(
            invoke(
                &w,
                "get_setting",
                serde_json::json!({ "key": "notifications.dnd" })
            )
            .unwrap(),
            "1"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn desktop_storage_needs_no_access_and_no_folder_picker() {
        let dir = temp("nt-app-storage");
        let (_app, w) = app(&dir);
        assert_eq!(
            invoke(&w, "storage_access", serde_json::json!({})).unwrap(),
            true
        );
        assert!(invoke(&w, "request_storage_access", serde_json::json!({})).is_ok());
        // Desktop folders come from the dialog plugin.
        assert!(invoke(&w, "pick_share_folder", serde_json::json!({})).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// CI fails when the committed bindings differ from the Rust API.
    /// Regenerate with `pnpm bindings` (UPDATE_BINDINGS=1).
    #[test]
    fn typescript_bindings_are_up_to_date() {
        let committed = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(crate::BINDINGS_PATH);
        if std::env::var_os("UPDATE_BINDINGS").is_some() {
            crate::export_bindings(&committed);
            return;
        }
        let fresh = temp("nt-bindings").join("bindings.ts");
        crate::export_bindings(&fresh);
        let (a, b) = (
            std::fs::read_to_string(&fresh).unwrap(),
            std::fs::read_to_string(&committed).unwrap_or_default(),
        );
        assert!(
            a == b,
            "ui/src/lib/ipc/bindings.ts is stale: run `pnpm bindings`"
        );
    }
}
