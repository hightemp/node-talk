// The Kotlin plugin is only called from Rust (`run_mobile_plugin`), so no
// commands are exposed to the WebView; the builder links the Android
// library into the app's Gradle project.
const COMMANDS: &[&str] = &[];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
