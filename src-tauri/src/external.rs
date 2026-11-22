//! Opening things outside the app (T-609, T-610): files of known
//! transfers, safe URLs, and the navigation guard that keeps the WebView
//! on the app's own origin.

/// Schemes the UI may open in the default handler.
const SAFE_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// Validates a URL the user clicked in a message.
pub fn validate_external_url(raw: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    if !SAFE_SCHEMES.contains(&url.scheme()) {
        return Err(format!("scheme {}: not allowed", url.scheme()));
    }
    if url.scheme() != "mailto" && url.host_str().is_none_or(str::is_empty) {
        return Err("URL has no host".into());
    }
    Ok(url)
}

/// Whether the main WebView may navigate to `url`: only the bundled app
/// (and the Vite dev server in debug builds). Everything else goes
/// through `open_url`.
pub fn navigation_allowed(url: &url::Url, dev_server: Option<&url::Url>) -> bool {
    let app_origin = match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    };
    app_origin || dev_server.is_some_and(|dev| dev.origin() == url.origin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_links_open() {
        assert!(validate_external_url("https://example.org/a?b=1").is_ok());
        assert!(validate_external_url(" http://192.168.1.10:8080 ").is_ok());
        assert!(validate_external_url("mailto:someone@example.org").is_ok());
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://host/share",
            "ftp://x",
            "notaurl",
            "http://",
            "data:text/html,x",
        ] {
            assert!(validate_external_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn webview_stays_on_the_app_origin() {
        let u = |s: &str| url::Url::parse(s).unwrap();
        let dev = u("http://localhost:5173/");
        assert!(navigation_allowed(&u("tauri://localhost/index.html"), None));
        assert!(navigation_allowed(&u("http://tauri.localhost/"), None));
        assert!(navigation_allowed(&u("https://tauri.localhost/chat"), None));
        assert!(navigation_allowed(
            &u("http://localhost:5173/settings"),
            Some(&dev)
        ));
        assert!(
            !navigation_allowed(&u("http://localhost:5173/"), None),
            "dev server only in debug"
        );
        assert!(!navigation_allowed(
            &u("http://localhost:5174/"),
            Some(&dev)
        ));
        assert!(!navigation_allowed(&u("https://example.org/"), Some(&dev)));
        assert!(
            !navigation_allowed(&u("file:///home/me/report.pdf"), None),
            "dropped files never navigate"
        );
        assert!(!navigation_allowed(&u("tauri://evil/"), None));
    }
}
