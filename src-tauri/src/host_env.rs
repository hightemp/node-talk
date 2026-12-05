//! The host's environment for programs we start (a file's viewer, the
//! browser). An AppImage's AppRun points `LD_LIBRARY_PATH`, `PATH`, Qt, GTK
//! and Python paths into the image; a system program that inherits them
//! loads the image's libraries and dies on start (gwenview: "undefined
//! symbol" in the system libcurl). Drop what points into `$APPDIR`.

use std::ffi::{OsStr, OsString};

/// Set by the AppImage runtime about the image itself.
const IMAGE_VARS: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// The environment for a host program, or `None` when not in an AppImage
/// (then the inherited one is right).
pub fn host_env<I>(vars: I) -> Option<Vec<(OsString, OsString)>>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    let vars: Vec<_> = vars.into_iter().collect();
    let appdir = vars
        .iter()
        .find(|(k, _)| k == "APPDIR")
        .and_then(|(_, v)| v.to_str())
        .map(|d| d.trim_end_matches('/').to_owned())
        .filter(|d| !d.is_empty())?;
    let inside = |p: &str| p == appdir || p.starts_with(&format!("{appdir}/"));
    Some(
        vars.into_iter()
            .filter(|(k, _)| !IMAGE_VARS.iter().any(|n| k == OsStr::new(n)))
            .filter_map(|(k, v)| {
                let Some(s) = v.to_str() else {
                    return Some((k, v));
                };
                if !s.split(':').any(inside) {
                    return Some((k, v));
                }
                let kept: Vec<&str> = s
                    .split(':')
                    .filter(|p| !p.is_empty() && !inside(p))
                    .collect();
                (!kept.is_empty()).then(|| (k, OsString::from(kept.join(":"))))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect()
    }

    #[test]
    fn outside_an_appimage_nothing_changes() {
        assert_eq!(host_env(env(&[("PATH", "/usr/bin"), ("HOME", "/h")])), None);
    }

    #[test]
    fn image_paths_are_dropped_and_host_paths_kept() {
        let d = "/tmp/.mount_NodeTaX";
        let got = host_env(env(&[
            ("APPDIR", d),
            ("APPIMAGE", "/h/NodeTalk.AppImage"),
            ("ARGV0", "/h/NodeTalk.AppImage"),
            ("OWD", "/h"),
            ("HOME", "/h"),
            (
                "LD_LIBRARY_PATH",
                "/tmp/.mount_NodeTaX/usr/lib/:/tmp/.mount_NodeTaX/usr/lib32/",
            ),
            (
                "PATH",
                "/tmp/.mount_NodeTaX/usr/bin/:/usr/local/bin:/usr/bin",
            ),
            ("GTK_PATH", "/tmp/.mount_NodeTaX//usr/lib/gtk-3.0"),
            (
                "GST_PLUGIN_SYSTEM_PATH",
                "/tmp/.mount_NodeTaX/usr/lib/gstreamer:",
            ),
            ("PYTHONHOME", "/tmp/.mount_NodeTaX/usr/"),
            (
                "XDG_DATA_DIRS",
                "/tmp/.mount_NodeTaX/usr/share/:/usr/share:/usr/local/share",
            ),
            // Another mount with the same prefix is not ours.
            ("OTHER", "/tmp/.mount_NodeTaXY/usr/lib"),
            ("GTK_THEME", "Adwaita:dark"),
        ]))
        .unwrap();
        assert_eq!(
            got,
            env(&[
                ("HOME", "/h"),
                ("PATH", "/usr/local/bin:/usr/bin"),
                ("XDG_DATA_DIRS", "/usr/share:/usr/local/share"),
                ("OTHER", "/tmp/.mount_NodeTaXY/usr/lib"),
                ("GTK_THEME", "Adwaita:dark"),
            ])
        );
    }
}
