//! T-1401: WebKitGTK's DMA-BUF renderer aborts at start on some GPUs
//! (NVIDIA with the proprietary driver: "Could not create GBM EGL
//! display: EGL_NOT_INITIALIZED"). The Linux app turns it off with
//! `WEBKIT_DISABLE_DMABUF_RENDERER=1` unless the user set the variable
//! (any value, `0` included, wins). Compositing still runs on the GPU;
//! frames are handed over by copy instead of shared buffers.
//!
//! The environment must be set before WebKit reads it, and
//! `std::env::set_var` is unsafe (the workspace forbids `unsafe`), so the
//! process re-executes itself once with the variable: same PID, same
//! arguments, nothing else started yet.

use std::ffi::OsStr;

pub const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

/// The value to add for the current setting, `None` to leave it alone.
pub fn default_for(current: Option<&OsStr>) -> Option<&'static str> {
    current.is_none().then_some("1")
}

/// Re-executes the process with [`VAR`] when it is missing. Returns only
/// when nothing had to change or the exec failed (then the app starts as
/// before).
#[cfg(all(target_os = "linux", not(test)))]
pub fn apply() {
    use std::os::unix::process::CommandExt;
    let Some(value) = default_for(std::env::var_os(VAR).as_deref()) else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut args = std::env::args_os();
    let mut cmd = std::process::Command::new(exe);
    if let Some(arg0) = args.next() {
        cmd.arg0(arg0);
    }
    let err = cmd.args(args).env(VAR, value).exec();
    eprintln!("nodetalk: could not restart with {VAR}={value}: {err}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn turns_the_renderer_off_when_unset() {
        assert_eq!(default_for(None), Some("1"));
    }

    #[test]
    fn any_value_the_user_set_wins() {
        for v in ["0", "1", ""] {
            assert_eq!(default_for(Some(&OsString::from(v))), None, "{v:?}");
        }
    }
}
