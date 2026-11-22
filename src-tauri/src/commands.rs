//! Tauri commands: thin typed adapters over `nodetalk-core`.

use serde::Serialize;

/// Basic information about the running application.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: &'static str,
    pub platform: &'static str,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: nodetalk_core::VERSION,
        platform: std::env::consts::OS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_reports_core_version_and_platform() {
        let info = app_info();
        assert_eq!(info.version, nodetalk_core::VERSION);
        assert_eq!(info.platform, std::env::consts::OS);
    }

    #[test]
    fn app_info_serializes_with_camel_case_keys() {
        let json = serde_json::to_value(app_info()).unwrap();
        assert!(json.get("version").is_some());
        assert!(json.get("platform").is_some());
    }
}
