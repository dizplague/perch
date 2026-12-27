use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result, error::IoContext, text::is_safe_url};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub double_tap: DoubleTapKey,
    pub launch_at_login: bool,
    pub theme: Theme,
    pub accent: String,
    pub file_folders: Vec<PathBuf>,
    pub search_bookmarks: bool,
    pub web_searches: Vec<WebSearch>,
    pub clipboard: ClipboardSettings,
    pub expand_snippets: bool,
    pub restore_clipboard: bool,
    /// Set after the first run.
    pub onboarded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoubleTapKey {
    Off,
    Ctrl,
    Shift,
    Alt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebSearch {
    pub keyword: String,
    pub name: String,
    /// Contains `{query}`.
    pub url: String,
    /// Offer this search when nothing else matches.
    pub fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardSettings {
    pub text: bool,
    pub images: bool,
    pub files: bool,
    pub text_retention: Retention,
    pub image_retention: Retention,
    pub file_retention: Retention,
    pub ignore_concealed: bool,
    /// Executable names, compared without case.
    pub ignored_apps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Retention {
    #[serde(rename = "1d")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "28d")]
    Month,
    #[serde(rename = "84d")]
    Quarter,
}

impl Retention {
    #[must_use]
    pub const fn seconds(self) -> i64 {
        86_400
            * match self {
                Self::Day => 1,
                Self::Week => 7,
                Self::Month => 28,
                Self::Quarter => 84,
            }
    }
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            text: false,
            images: false,
            files: false,
            text_retention: Retention::Week,
            image_retention: Retention::Day,
            file_retention: Retention::Day,
            ignore_concealed: true,
            ignored_apps: [
                "1Password.exe",
                "Bitwarden.exe",
                "KeePass.exe",
                "KeePassXC.exe",
                "Dashlane.exe",
                "CredentialUIBroker.exe",
            ]
            .map(String::from)
            .into(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let web = |keyword: &str, name: &str, url: &str, fallback| WebSearch {
            keyword: keyword.into(),
            name: name.into(),
            url: url.into(),
            fallback,
        };
        Self {
            hotkey: "Alt+Space".into(),
            double_tap: DoubleTapKey::Off,
            launch_at_login: false,
            theme: Theme::System,
            accent: "#0F766E".into(),
            file_folders: Vec::new(),
            search_bookmarks: true,
            web_searches: vec![
                web(
                    "g",
                    "Google",
                    "https://www.google.com/search?q={query}",
                    true,
                ),
                web(
                    "ddg",
                    "DuckDuckGo",
                    "https://duckduckgo.com/?q={query}",
                    true,
                ),
                web(
                    "wiki",
                    "Wikipedia",
                    "https://en.wikipedia.org/w/index.php?search={query}",
                    true,
                ),
                web(
                    "yt",
                    "YouTube",
                    "https://www.youtube.com/results?search_query={query}",
                    false,
                ),
            ],
            clipboard: ClipboardSettings::default(),
            expand_snippets: false,
            restore_clipboard: true,
            onboarded: false,
        }
    }
}

impl Settings {
    /// Loads settings. A damaged file is set aside and defaults are used.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            log::error!("settings are damaged, using defaults: {e}");
            let _ = fs::rename(path, path.with_extension("damaged.json"));
            Self::default()
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn validate(&self) -> Result<()> {
        if self.hotkey.trim().is_empty() && self.double_tap == DoubleTapKey::Off {
            return Err(Error::invalid(
                "Choose a hotkey or a double-tap key to open Perch.",
            ));
        }
        let accent_ok = self.accent.len() == 7
            && self.accent.starts_with('#')
            && self.accent[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !accent_ok {
            return Err(Error::invalid("The accent colour must look like #0F766E."));
        }
        let mut keywords = std::collections::HashSet::new();
        for search in &self.web_searches {
            if search.keyword.is_empty() || search.keyword.contains(char::is_whitespace) {
                return Err(Error::invalid(format!(
                    "The web search “{}” needs a keyword without spaces.",
                    search.name
                )));
            }
            if !keywords.insert(search.keyword.to_lowercase()) {
                return Err(Error::invalid(format!(
                    "Two web searches use the keyword “{}”.",
                    search.keyword
                )));
            }
            if !is_safe_url(&search.url) || !search.url.contains("{query}") {
                return Err(Error::invalid(format!(
                    "The address for “{}” must be a web address containing {{query}}.",
                    search.name
                )));
            }
        }
        Ok(())
    }
}

/// Writes a temporary file, then renames it, so a crash cannot leave half a file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes).at(&temporary)?;
    fs::rename(&temporary, path).at(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_private() {
        let settings = Settings::default();
        settings.validate().unwrap();
        let c = settings.clipboard;
        assert!(!c.text && !c.images && !c.files && !settings.expand_snippets);
    }

    #[test]
    fn round_trips_and_survives_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        assert_eq!(Settings::load(&path).hotkey, "Alt+Space");
        fs::write(&path, "{oops").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(dir.path().join("settings.damaged.json").exists());
    }

    #[test]
    fn rejects_bad_web_searches() {
        let mut settings = Settings::default();
        settings.web_searches[0].url = "https://example.com".into();
        assert!(settings.validate().is_err());
        settings = Settings::default();
        settings.web_searches[1].keyword = "G".into();
        assert!(settings.validate().is_err());
    }
}
