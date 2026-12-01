use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, io, path::PathBuf};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    Hidden,
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub corner: Corner,
    pub taskbar: bool,
    pub taskbar_batteries: bool,
    pub fps: bool,
    pub gpu: Option<String>,
    pub hidden_devices: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            corner: Corner::TopLeft,
            taskbar: false,
            taskbar_batteries: true,
            fps: true,
            gpu: None,
            hidden_devices: BTreeSet::new(),
        }
    }
}

fn local_app_data() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is unavailable"))
}

fn settings_path(root: &std::path::Path, app: &str) -> PathBuf {
    root.join(app).join("settings.json")
}

pub fn load() -> Settings {
    local_app_data().map_or_else(|_| Settings::default(), |root| load_from(&root))
}

fn load_from(root: &std::path::Path) -> Settings {
    let bytes = match fs::read(settings_path(root, "StatBar")) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::read(settings_path(root, "RustPerfRibbon"))
        }
        result => result,
    };
    bytes
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> io::Result<()> {
    let path = settings_path(&local_app_data()?, "StatBar");
    fs::create_dir_all(path.parent().expect("settings directory"))?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        fs::write(&temporary, serde_json::to_vec_pretty(settings)?)?;
        if unsafe {
            MoveFileExW(
                crate::win::path_wide(&temporary).as_ptr(),
                crate::win::path_wide(&path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(crate::win::last_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_are_used_until_statbar_saves_its_own_settings() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("statbar-settings-test-{}", std::process::id()));
        let legacy = settings_path(&root, "RustPerfRibbon");
        let current = settings_path(&root, "StatBar");
        fs::create_dir_all(legacy.parent().unwrap())?;
        fs::create_dir_all(current.parent().unwrap())?;
        fs::write(&legacy, r#"{"corner":"bottom-right","taskbar":true}"#)?;
        let inherited = load_from(&root);
        fs::write(&current, r#"{"corner":"top-right"}"#)?;
        let saved = load_from(&root);
        fs::remove_file(&legacy)?;
        fs::remove_file(&current)?;
        fs::remove_dir(legacy.parent().unwrap())?;
        fs::remove_dir(current.parent().unwrap())?;
        fs::remove_dir(&root)?;
        assert_eq!(inherited.corner, Corner::BottomRight);
        assert!(inherited.taskbar);
        assert_eq!(saved.corner, Corner::TopRight);
        assert!(!saved.taskbar);
        Ok(())
    }
}
