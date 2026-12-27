use serde::Serialize;

use crate::Result;

/// What happens when an item is chosen. Never sent to the web view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Launch an application by its platform target.
    LaunchApp(String),
    OpenPath(String),
    OpenUrl(String),
    PasteClip(i64),
    PasteSnippet(i64),
    RunFlow {
        workflow: String,
        flow: String,
        arg: String,
        variables: Vec<(String, String)>,
    },
    /// Replace the text in the search field.
    SetQuery(String),
    OpenSettings,
    /// Shown for information only.
    None,
}

/// An operation offered for an item. The first one runs on Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verb {
    Open,
    RunAsAdmin,
    Reveal,
    CopyPath,
    CopyUrl,
    Paste,
    Copy,
    Delete,
    Run,
}

impl Action {
    #[must_use]
    pub fn verbs(&self) -> &'static [Verb] {
        match self {
            Self::LaunchApp(_) => &[Verb::Open, Verb::RunAsAdmin],
            Self::OpenPath(_) => &[Verb::Open, Verb::Reveal, Verb::CopyPath],
            Self::OpenUrl(_) => &[Verb::Open, Verb::CopyUrl],
            Self::PasteClip(_) => &[Verb::Paste, Verb::Copy, Verb::Delete],
            Self::PasteSnippet(_) => &[Verb::Paste, Verb::Copy],
            Self::RunFlow { .. } => &[Verb::Run],
            Self::SetQuery(_) | Self::OpenSettings => &[Verb::Open],
            Self::None => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Icon {
    /// Ask the platform for the icon of this app or file.
    Target(String),
    /// A named symbol drawn by the UI.
    Symbol(&'static str),
}

/// A search result.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    /// Stable across searches; used for ranking.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: Icon,
    #[serde(skip)]
    pub action: Action,
}

impl Item {
    #[must_use]
    pub fn verbs(&self) -> &'static [Verb] {
        self.action.verbs()
    }
}

/// What the UI should do after an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Effect {
    Hide,
    SetQuery(String),
    /// Stay open and search again, for example after a deletion.
    Refresh,
    OpenSettings,
}

/// Operating-system services used by the engine.
pub trait Host: Send + Sync {
    fn launch_app(&self, target: &str, admin: bool) -> Result<()>;
    fn open_path(&self, path: &str) -> Result<()>;
    fn open_url(&self, url: &str) -> Result<()>;
    fn reveal(&self, path: &str) -> Result<()>;
    fn clipboard_text(&self) -> Option<String>;
    fn copy(&self, content: &Content) -> Result<()>;
    /// Hides the launcher and pastes into the application that was active before it.
    fn paste(&self, content: &Content) -> Result<()>;
    fn notify(&self, title: &str, body: &str) -> Result<()>;
}

/// Clipboard contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    /// Path of a PNG file.
    Image(std::path::PathBuf),
    Files(Vec<String>),
}
