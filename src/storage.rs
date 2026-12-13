use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub(crate) font: Option<String>,
    pub(crate) font_size: u32,
    pub(crate) word_wrap: bool,
    pub(crate) line_numbers: bool,
    pub(crate) tab_width: u32,
    pub(crate) dark_mode: bool,
    pub(crate) highlight_current_line: bool,
    pub(crate) show_right_margin: bool,
    pub(crate) auto_indent: bool,
    pub(crate) insert_spaces: bool,
    pub(crate) autosave: bool,
    pub(crate) autosave_interval: u32,
    pub(crate) style_scheme: Option<String>,
    pub(crate) disabled_plugins: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            font: None,
            font_size: 11,
            word_wrap: true,
            line_numbers: false,
            tab_width: 4,
            dark_mode: false,
            highlight_current_line: true,
            show_right_margin: false,
            auto_indent: true,
            insert_spaces: true,
            autosave: true,
            autosave_interval: 30,
            style_scheme: None,
            disabled_plugins: Vec::new(),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct PersistedState {
    #[serde(default)]
    pub(crate) recent: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) session: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) active: Option<PathBuf>,
    #[serde(default)]
    pub(crate) preferences: Preferences,
}

pub(crate) fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("rustpad").join("state.json")
}

pub(crate) fn load_state() -> PersistedState {
    std::fs::read_to_string(state_path())
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

pub(crate) fn save_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".to_string());
    let temporary = directory.join(format!(".{file_name}.tmp-{}", std::process::id()));

    {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }

    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_atomically_and_replaces_contents() {
        let directory = std::env::temp_dir().join(format!("rustpad-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("note.txt");

        save_atomic(&path, b"first").unwrap();
        save_atomic(&path, b"second").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn state_round_trips_through_json() {
        let state = PersistedState {
            recent: vec![PathBuf::from("/tmp/a.txt")],
            session: vec![PathBuf::from("/tmp/b.txt")],
            active: Some(PathBuf::from("/tmp/b.txt")),
            preferences: Preferences::default(),
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PersistedState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.recent, state.recent);
        assert_eq!(parsed.session, state.session);
        assert_eq!(parsed.active, state.active);
    }
}
