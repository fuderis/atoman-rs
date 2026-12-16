use chrono::{DateTime, Utc};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

/// Metadata of a config file: its path and the time of the last known change.
///
/// Kept in a static next to the config itself (the macro `Config` creates both).
#[derive(Default, Debug, Clone)]
pub struct ConfigMeta {
    pub(crate) path: PathBuf,
    pub(crate) modified: Option<DateTime<Utc>>,
    pub(crate) checked: Option<Instant>,
}

impl ConfigMeta {
    /// Creates metadata for the file (the file is considered up to date now).
    pub fn new<P: Into<PathBuf>>(path: P) -> Self {
        Self {
            path: path.into(),
            modified: Some(Utc::now()),
            checked: Some(Instant::now()),
        }
    }

    /// Returns config file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Marks the file as up to date now.
    pub(crate) fn touch(&mut self) {
        self.modified = Some(Utc::now());
        self.checked = Some(Instant::now());
    }
}
