//! Installing updates on desktop (T-1207, PRD §5.12 FR-UP6/FR-UP8).
//! The core finds and verifies offers (T-1203); this decides how the
//! running package can update and drives `tauri-plugin-updater` for the
//! self-updating ones: Windows NSIS/MSI, macOS `.app`, Linux AppImage.
//! deb/rpm and the portable zip get a download link instead.

use serde::Serialize;

/// How this installation takes an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum InstallKind {
    /// Download, verify and install in place, then restart.
    SelfUpdate,
    /// The package manager or the user installs it: show a link.
    Link,
    /// Android: the system installer, through our plugin (T-1208).
    Android,
}

/// Marker file next to the executable in the portable Windows zip.
pub const PORTABLE_MARKER: &str = "NodeTalk.portable";

/// FR-UP6: the package type decides. `bundle` is Tauri's runtime bundle
/// type name (`nsis`, `msi`, `app`, `dmg`, `appimage`, `deb`, `rpm`).
pub fn install_kind(os: &str, bundle: Option<&str>, portable: bool) -> InstallKind {
    match os {
        "android" => InstallKind::Android,
        "windows" if !portable && matches!(bundle, Some("nsis" | "msi")) => InstallKind::SelfUpdate,
        "macos" if matches!(bundle, Some("app" | "dmg")) => InstallKind::SelfUpdate,
        "linux" if bundle == Some("appimage") => InstallKind::SelfUpdate,
        _ => InstallKind::Link,
    }
}

/// Where people download releases by hand.
pub const DOWNLOAD_PAGE: &str = "https://github.com/hightemp/node-talk/releases";

/// The running build's install kind.
#[cfg_attr(test, allow(dead_code))]
pub fn current_kind() -> InstallKind {
    let bundle = bundle_name();
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(PORTABLE_MARKER).exists()))
        .unwrap_or(false);
    install_kind(std::env::consts::OS, bundle, portable)
}

#[cfg(desktop)]
fn bundle_name() -> Option<&'static str> {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    Some(match bundle_type()? {
        BundleType::Nsis => "nsis",
        BundleType::Msi => "msi",
        BundleType::App => "app",
        BundleType::Dmg => "dmg",
        BundleType::AppImage => "appimage",
        BundleType::Deb => "deb",
        BundleType::Rpm => "rpm",
    })
}

#[cfg(mobile)]
fn bundle_name() -> Option<&'static str> {
    None
}

/// Why an install did not start now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum InstallBlock {
    /// Files are being sent or received (FR-UP8): try later or on quit.
    TransfersActive,
    /// Android: "install unknown apps" is off; its settings were opened.
    #[cfg_attr(desktop, allow(dead_code))]
    NeedsPermission,
}

/// FR-UP8: never while transfers run.
pub fn blocked(active_transfers: usize) -> Option<InstallBlock> {
    (active_transfers > 0).then_some(InstallBlock::TransfersActive)
}

/// The version this start updated from, if any (FR-UP10 "What's new").
pub struct UpdatedFrom(pub Option<String>);

/// Install on quit was requested (FR-UP8).
#[derive(Default)]
pub struct PendingInstall(pub std::sync::atomic::AtomicBool);

/// Downloads, verifies (plugin, with our newest trusted key), says `bye`
/// and installs. On Windows the installer takes over and the process
/// exits; elsewhere the caller restarts.
#[cfg(all(desktop, not(test)))]
pub async fn download_and_install(
    app: &tauri::AppHandle<crate::AppRuntime>,
    node: &nodetalk_core::api::NodeTalk,
) -> Result<bool, nodetalk_core::api::ApiError> {
    use nodetalk_core::api::{ApiError, ApiErrorKind};
    use tauri_plugin_updater::UpdaterExt;
    let err = |e: tauri_plugin_updater::Error| ApiError::new(ApiErrorKind::Io, e);
    let status = node.update_status().await?;
    let url = format!(
        "{}/{}.json",
        nodetalk_core::update::DEFAULT_BASE_URL,
        match status.channel {
            nodetalk_core::update::Channel::Beta => "beta",
            nodetalk_core::update::Channel::Stable => "stable",
        }
    );
    let key =
        node.update_signing_keys().await?.pop().ok_or_else(|| {
            ApiError::new(ApiErrorKind::InvalidState, "no update key in this build")
        })?;
    let updater = app
        .updater_builder()
        .pubkey(key)
        .endpoints(vec![
            url.parse()
                .map_err(|e| ApiError::new(ApiErrorKind::InvalidInput, e))?,
        ])
        .map_err(err)?
        .build()
        .map_err(err)?;
    let Some(update) = updater.check().await.map_err(err)? else {
        return Ok(false);
    };
    let bytes = update.download(|_, _| {}, || {}).await.map_err(err)?;
    node.shutdown().await;
    update.install(bytes).map_err(err)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_type_decides_how_to_update() {
        use InstallKind::*;
        assert_eq!(install_kind("windows", Some("nsis"), false), SelfUpdate);
        assert_eq!(install_kind("windows", Some("msi"), false), SelfUpdate);
        assert_eq!(
            install_kind("windows", Some("nsis"), true),
            Link,
            "portable zip"
        );
        assert_eq!(install_kind("windows", None, false), Link);
        assert_eq!(install_kind("macos", Some("app"), false), SelfUpdate);
        assert_eq!(install_kind("macos", Some("dmg"), false), SelfUpdate);
        assert_eq!(install_kind("linux", Some("appimage"), false), SelfUpdate);
        assert_eq!(install_kind("linux", Some("deb"), false), Link);
        assert_eq!(install_kind("linux", Some("rpm"), false), Link);
        assert_eq!(install_kind("linux", None, false), Link, "cargo run");
        assert_eq!(install_kind("android", None, false), Android);
    }

    #[test]
    fn installs_wait_for_transfers() {
        assert_eq!(blocked(0), None);
        assert_eq!(blocked(2), Some(InstallBlock::TransfersActive));
    }
}
