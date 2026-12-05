//! Guards for the security configuration (T-603): capabilities stay
//! minimal and the CSP stays strict. These tests fail when someone
//! widens them without a deliberate review.

#[cfg(test)]
mod tests {
    use serde_json::Value;

    fn read(rel: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
    }

    fn capabilities() -> Vec<Value> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                serde_json::from_str(&std::fs::read_to_string(e.unwrap().path()).unwrap()).unwrap()
            })
            .collect()
    }

    #[test]
    fn capabilities_grant_no_broad_sets_and_no_remote_origins() {
        for cap in capabilities() {
            assert!(
                cap.get("remote").is_none(),
                "remote content must never reach IPC: {cap}"
            );
            for p in cap["permissions"].as_array().unwrap() {
                let id = p.as_str().map_or_else(
                    || p["identifier"].as_str().unwrap().to_owned(),
                    str::to_owned,
                );
                assert!(
                    !id.ends_with(":default"),
                    "broad permission set {id}; list explicit allow-* entries"
                );
                assert!(
                    !id.starts_with("fs:allow-") || id.contains("scope"),
                    "unscoped fs permission {id}"
                );
                assert!(
                    !id.contains("allow-execute") && !id.contains("shell:"),
                    "process execution not allowed: {id}"
                );
            }
        }
    }

    #[test]
    fn csp_is_strict() {
        let conf = read("tauri.conf.json");
        let csp = &conf["app"]["security"]["csp"];
        assert_eq!(csp["default-src"], "'self'");
        // 'self': the bundled emoji data (T-1403), fetched as data, not code.
        assert_eq!(csp["connect-src"], "'self' ipc: http://ipc.localhost");
        let all = csp
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!all.contains("unsafe-eval"), "no eval");
        assert!(
            !all.contains("http:") || all.contains("http://ipc.localhost"),
            "no remote http sources"
        );
        assert!(!all.contains("https:"), "no remote https sources");
        assert!(!all.contains('*'), "no wildcards");
        assert_eq!(conf["app"]["security"]["freezePrototype"], true);
    }

    #[test]
    fn browser_behaviour_is_locked_down() {
        for file in ["tauri.conf.json", "tauri.macos.conf.json"] {
            let w = &read(file)["app"]["windows"][0];
            assert_eq!(
                w["zoomHotkeysEnabled"], false,
                "{file}: app zoom is a setting, not ctrl+wheel"
            );
            assert_eq!(
                w["dragDropEnabled"], true,
                "{file}: drops become events, never navigations"
            );
            assert_eq!(w["allowLinkPreview"], false, "{file}");
            assert!(
                w.get("devtools").is_none_or(|v| v == false),
                "{file}: no devtools override"
            );
        }
        let manifest = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
        )
        .unwrap();
        assert!(
            !manifest.contains("\"devtools\""),
            "devtools feature would ship the inspector in release builds"
        );
    }
}
