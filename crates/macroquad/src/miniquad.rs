//! Tiny compatibility layer for the few `miniquad` paths the game calls
//! directly (mostly the Android soft-keyboard toggle).

pub mod window {
    /// Ask the platform to show or hide the on-screen keyboard.
    pub fn show_keyboard(show: bool) {
        crate::window::set_keyboard_visible(show);
    }
}

#[cfg(target_os = "android")]
pub mod native {
    pub mod android {
        use std::path::PathBuf;

        /// The activity's `getFilesDir()` reported by `android-activity`.
        pub fn internal_data_path() -> Option<PathBuf> {
            crate::window::android_data_dir()
        }
    }
}
