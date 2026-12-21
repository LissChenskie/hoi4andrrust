//! Platform helpers exposed by the Vulkan window backend: soft-keyboard control
//! and the Android app-private data directory.

/// Ask the platform to show or hide the on-screen keyboard.
pub fn show_keyboard(show: bool) {
    crate::window::set_keyboard_visible(show);
}

#[cfg(target_os = "android")]
pub mod android {
    use std::path::PathBuf;

    /// The activity's `getFilesDir()` reported by `android-activity`.
    pub fn internal_data_path() -> Option<PathBuf> {
        crate::window::android_data_dir()
    }
}
