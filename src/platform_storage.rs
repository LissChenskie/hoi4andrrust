//! Writable app-private files on Android; desktop keeps the existing data folder.
use std::path::PathBuf;
pub fn game_file(name: &str) -> Result<PathBuf, String> {
    if name.contains('/') || name.contains('\\') || name.is_empty() {
        return Err("Invalid app file name".into());
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(PathBuf::from("data").join(name))
    }
    #[cfg(target_os = "android")]
    {
        let directory = macroquad::miniquad::native::android::internal_data_path()
            .ok_or_else(|| "Android app data directory unavailable".to_string())?;
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        Ok(directory.join(name))
    }
}
