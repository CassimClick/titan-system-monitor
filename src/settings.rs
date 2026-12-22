//! What the user chose, kept in one small file.

use crate::tray::Show;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub menu_bar: Show,
    pub logo: String,
    pub theme: String,
    pub dark: bool,
    /// How see-through the windows are, 0 to 100. None until the slider is used: each theme has its own.
    pub clear: Option<u8>,
    /// Open at login, and where Titan was when macOS was last asked to do that.
    pub login: bool,
    pub login_path: String,
    /// The menu bar panel stays open when the user clicks somewhere else.
    pub pinned: bool,
}

pub const THEMES: [&str; 4] = ["dusk", "ocean", "amber", "glass"];

impl Settings {
    /// The theme, or the first one if the file names something Titan does not have.
    pub fn theme(&self) -> &str {
        THEMES.iter().find(|t| **t == self.theme).unwrap_or(&THEMES[0])
    }

    /// What the pages need to know to draw themselves.
    pub fn look(&self) -> serde_json::Value {
        serde_json::json!({ "theme": self.theme(), "mode": self.mode(), "clear": self.clear.map(|c| c.min(100)) })
    }

    pub fn mode(&self) -> &'static str {
        if self.dark { "dark" } else { "light" }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { menu_bar: Show::default(), logo: "rocket-blue".into(), theme: THEMES[0].into(), dark: true, clear: None, login: true, login_path: String::new(), pinned: false }
    }
}

pub struct Store {
    pub dir: PathBuf,
    now: Mutex<Settings>,
}

fn read(dir: &Path) -> Settings {
    std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes beside the file first, so a crash midway cannot damage the old one.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("new");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(temp, path)
}

impl Store {
    pub fn open(app: &AppHandle) -> tauri::Result<Self> {
        Ok(Self::at(app.path().app_config_dir()?))
    }

    pub fn at(dir: PathBuf) -> Self {
        Self { now: Mutex::new(read(&dir)), dir }
    }

    pub fn get(&self) -> Settings {
        self.now.lock().unwrap().clone()
    }

    /// Changes one thing and keeps the rest. Nothing changes if it cannot be saved.
    pub fn set(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut now = self.now.lock().unwrap();
        let mut next = now.clone();
        change(&mut next);
        let json = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        write(&self.dir.join("settings.json"), &json).map_err(|e| format!("Titan could not save that: {e}"))?;
        *now = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart_and_do_not_overwrite_each_other() {
        let dir = std::env::temp_dir().join(format!("titan-settings-{}", std::process::id()));
        let s = Store::at(dir.clone());
        assert_eq!(s.get().logo, "rocket-blue");
        s.set(|s| s.logo = "custom".into()).unwrap();
        s.set(|s| s.menu_bar = Show::Cpu).unwrap();
        let again = Store::at(dir.clone()).get();
        assert!(again.logo == "custom" && again.menu_bar == Show::Cpu);
        std::fs::write(dir.join("settings.json"), "damaged").unwrap();
        assert_eq!(Store::at(dir.clone()).get().logo, "rocket-blue");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn older_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"menu_bar":"cpu"}"#).unwrap();
        assert!(s.menu_bar == Show::Cpu && s.logo == "rocket-blue" && s.theme() == "dusk" && s.mode() == "dark" && s.login);
        let odd: Settings = serde_json::from_str(r#"{"theme":"';alert(1)//","dark":false,"clear":250}"#).unwrap();
        assert_eq!(odd.look(), serde_json::json!({ "theme": "dusk", "mode": "light", "clear": 100 }));
        assert!(s.look()["clear"].is_null());
    }
}
