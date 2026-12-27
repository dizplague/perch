use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Something the user can correct. The text is shown as is.
    #[error("{0}")]
    Invalid(String),
    #[error("{0} no longer exists")]
    NotFound(&'static str),
    #[error("The script failed: {0}")]
    Script(String),
    #[error("Cancelled")]
    Cancelled,
    #[error("Database problem: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Could not access {path}: {source}")]
    File {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Unreadable data: {0}")]
    Json(#[from] serde_json::Error),
    /// Failure reported by the operating system through a [`crate::model::Host`].
    #[error("{0}")]
    Host(String),
}

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

/// Attaches the path to an I/O error.
pub(crate) trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::File {
            path: path.into(),
            source,
        })
    }
}
