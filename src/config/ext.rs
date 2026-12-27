use super::{ConfigDocs, ConfigError, ConfigMeta};
use crate::{Error, State};

use chrono::{DateTime, Utc};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    future::Future,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::fs;

/// File-backed global config.
///
/// Everything about the file is implemented here by default. The type only has to provide
/// access to its global state, which is what `#[derive(Config)]` does (plus `init`, `get`, `lock`).
///
/// ```ignore
/// use atoman::{Config, ConfigExt};
///
/// #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, Config)]
/// struct App {
///     /// Listen port.
///     port: u16,
/// }
///
/// App::init("app.toml").await?;
/// println!("{}", App::get().port);
///
/// let mut app = App::lock().await;
/// app.port = 8080;
/// app.save().await?;
/// ```
pub trait ConfigExt:
    ConfigDocs + Default + Clone + Serialize + DeserializeOwned + Send + Sync + 'static
{
    /// Global state of the config.
    fn state() -> &'static State<Self>;

    /// Global state of the config file metadata.
    fn meta() -> &'static State<ConfigMeta>;

    /// Returns config file path (empty until the config is initialized).
    fn path() -> PathBuf {
        Self::meta().get().path.clone()
    }

    /// Parses config from a raw text (the format is chosen by the `path` extension).
    fn parse_as<P: AsRef<Path>>(path: P, contents: &str) -> Result<Self, Error> {
        let _ = contents;

        match format_of(path.as_ref()).as_str() {
            #[cfg(feature = "toml-config")]
            "TOML" => toml::from_str(contents)
                .map_err(|e| ConfigError::TomlParseError(e.into()))
                .map_err(Error::from),

            #[cfg(feature = "json-config")]
            "JSON" => serde_json::from_str(contents)
                .map_err(|e| ConfigError::JsonParseError(e.into()))
                .map_err(Error::from),

            ext => Err(ConfigError::UnsupportedExt(ext.to_owned()).into()),
        }
    }

    /// Parses config from a raw text using the global config file path (does not modify the state).
    fn parse(contents: &str) -> Result<Self, Error> {
        Self::parse_as(Self::path(), contents)
    }

    /// Serializes config to a string (the format is chosen by the `path` extension).
    ///
    /// For TOML the doc comments of the type are written as comments.
    #[allow(unreachable_code)]
    fn to_string_as<P: AsRef<Path>>(&self, path: P) -> Result<String, Error> {
        match format_of(path.as_ref()).as_str() {
            #[cfg(feature = "toml-config")]
            "TOML" => {
                super::toml_doc::render(self, None, Some(&Self::config_docs())).map_err(Error::from)
            }

            #[cfg(feature = "json-config")]
            "JSON" => serde_json::to_string_pretty(self)
                .map_err(|e| ConfigError::JsonSerializeError(e.into()))
                .map_err(Error::from),

            ext => Err(ConfigError::UnsupportedExt(ext.to_owned()).into()),
        }
    }

    /// Serializes config to a string using the global config file path format.
    fn to_string(&self) -> Result<String, Error> {
        self.to_string_as(Self::path())
    }

    /// Reads config from the file.
    fn read_from<P: AsRef<Path> + Send>(
        path: P,
    ) -> impl Future<Output = Result<Self, Error>> + Send {
        async move {
            let path = path.as_ref();
            let contents = fs::read_to_string(path).await.map_err(Error::from)?;

            Self::parse_as(path, &contents)
        }
    }

    /// Reads actual data of the global config file (does not modify the state).
    fn read() -> impl Future<Output = Result<Self, Error>> + Send {
        Self::read_from(Self::path())
    }

    /// Reads config from the file or creates the file with default values.
    fn load<P: AsRef<Path> + Send>(path: P) -> impl Future<Output = Result<Self, Error>> + Send {
        async move {
            let path = path.as_ref();

            if path.exists() {
                Self::read_from(path).await
            } else {
                let this = Self::default();
                this.write(path).await?;
                Ok(this)
            }
        }
    }

    /// Writes config to the file safely using a temp file (does not change the global path).
    ///
    /// For TOML the doc comments of the type are written as comments, and comments
    /// that already exist in the file are kept.
    #[allow(unreachable_code, unused_variables)] // without a format feature nothing can be written
    fn write<P: AsRef<Path> + Send>(
        &self,
        path: P,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async move {
            let path = path.as_ref();

            // 1. Definition of extension and serialization
            let contents: String = match format_of(path).as_str() {
                #[cfg(feature = "toml-config")]
                "TOML" => {
                    // comments of the current file are kept
                    let old = fs::read_to_string(path).await.ok();

                    super::toml_doc::render(self, old.as_deref(), Some(&Self::config_docs()))
                        .map_err(Error::from)?
                }

                #[cfg(feature = "json-config")]
                "JSON" => serde_json::to_string_pretty(self)
                    .map_err(|e| ConfigError::JsonSerializeError(e.into()))
                    .map_err(Error::from)?,

                ext => return Err(ConfigError::UnsupportedExt(ext.to_owned()).into()),
            };

            // 2. Creating parent directory if it does not exist.
            if let Some(parent_dir) = path.parent() {
                fs::create_dir_all(parent_dir).await?;
            }

            // 3. Generating a path to a temporary file (e.g., config.toml.tmp)
            let tmp_path = path.with_extension(format!(
                "{}.tmp",
                path.extension().and_then(|s| s.to_str()).unwrap_or("")
            ));

            // 4. Writing to a temporary file
            fs::write(&tmp_path, &contents).await?;

            // 5. Forcing OS buffers to be flushed to the physical disk (fsync)
            // (to ensure that data is physically written before renaming)
            if let Ok(file) = fs::File::open(&tmp_path).await {
                let _ = file.sync_all().await;
            }

            // 6. Atomic renaming: .tmp replaces the original file
            if let Err(e) = fs::rename(&tmp_path, path).await {
                // if the renaming fails, clean up the .tmp files
                let _ = fs::remove_file(&tmp_path).await;
                return Err(e.into());
            }

            Ok(())
        }
    }

    /// Saves config to the global config file.
    fn save(&self) -> impl Future<Output = Result<(), Error>> + Send {
        async move {
            let path = Self::path();

            if path.as_os_str().is_empty() {
                return Err(Error::Custom("The config is not initialized".to_owned()));
            }

            self.write(&path).await?;

            // update metadata regarding the time of changes
            Self::meta().lock().await.touch();
            Ok(())
        }
    }

    /// Synchronously reads config from the file.
    fn blocking_read_from<P: AsRef<Path>>(path: P) -> Result<Self, Error> {
        let path = path.as_ref();
        let contents = std::fs::read_to_string(path).map_err(Error::from)?;
        Self::parse_as(path, &contents)
    }

    /// Synchronously reads actual data of the global config file (does not modify the state).
    fn blocking_read() -> Result<Self, Error> {
        Self::blocking_read_from(Self::path())
    }

    /// Synchronously reads config from the file or creates the file with default values.
    fn blocking_load<P: AsRef<Path>>(path: P) -> Result<Self, Error> {
        let path = path.as_ref();

        if path.exists() {
            Self::blocking_read_from(path)
        } else {
            let this = Self::default();
            this.blocking_write(path)?;
            Ok(this)
        }
    }

    /// Synchronously writes config to the file safely using a temp file.
    #[allow(unreachable_code, unused_variables)]
    fn blocking_write<P: AsRef<Path>>(&self, path: P) -> Result<(), Error> {
        let path = path.as_ref();

        let contents: String = match format_of(path).as_str() {
            #[cfg(feature = "toml-config")]
            "TOML" => {
                let old = std::fs::read_to_string(path).ok();
                super::toml_doc::render(self, old.as_deref(), Some(&Self::config_docs()))
                    .map_err(Error::from)?
            }

            #[cfg(feature = "json-config")]
            "JSON" => serde_json::to_string_pretty(self)
                .map_err(|e| ConfigError::JsonSerializeError(e.into()))
                .map_err(Error::from)?,

            ext => return Err(ConfigError::UnsupportedExt(ext.to_owned()).into()),
        };

        if let Some(parent_dir) = path.parent()
            && !parent_dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent_dir)?;
        }

        let tmp_path = path.with_extension(format!(
            "{}.tmp",
            path.extension().and_then(|s| s.to_str()).unwrap_or("")
        ));

        std::fs::write(&tmp_path, &contents)?;

        if let Ok(file) = std::fs::File::open(&tmp_path) {
            let _ = file.sync_all();
        }

        if let Err(e) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e.into());
        }

        Ok(())
    }

    /// Synchronously saves config to the global config file.
    ///
    /// Note: `ConfigMeta` uses async `lock()`, so metadata is updated via `blocking_lock`
    /// only if your `State` exposes it, or leave `touch()` to the caller / async path.
    fn blocking_save(&self) -> Result<(), Error> {
        let path = Self::path();

        if path.as_os_str().is_empty() {
            return Err(Error::Custom("The config is not initialized".to_owned()));
        }

        self.blocking_write(&path)?;
        Ok(())
    }

    /// Returns true if the config file was changed since the last check/save
    /// (the file system is not touched more often than once per `millis`).
    fn check(millis: u64) -> impl Future<Output = Result<bool, Error>> + Send {
        async move {
            let interval = Duration::from_millis(millis);
            let meta = Self::meta();

            // check last checked time (dirty method for quick access to the latest cached state)
            if let Some(time) = meta.get().checked
                && time.elapsed() < interval
            {
                return Ok(false);
            }

            // locking state for update the metadata
            let mut guard = meta.lock().await;

            // check again in case the another task is already checked
            if let Some(time) = guard.checked
                && time.elapsed() < interval
            {
                return Ok(false);
            }

            // checking the actual file metadata
            let file_meta = fs::metadata(&guard.path).await?;
            let modified: DateTime<Utc> = file_meta.modified()?.into();

            if let Some(last_modified) = guard.modified
                && modified <= last_modified
            {
                // not changed: remember the check time to throttle the next ones
                guard.checked = Some(Instant::now());
                return Ok(false);
            }

            guard.checked = Some(Instant::now());
            Ok(true)
        }
    }

    /// Updates the global state from the config file if it was changed (returns true if updated).
    ///
    /// Waits for the active `lock()` guard, so don't call it while holding one.
    fn update() -> impl Future<Output = Result<bool, Error>> + Send {
        async move {
            if !Self::check(0).await? {
                return Ok(false);
            }

            let value = Self::read().await?;
            Self::state().set(value).await;
            Self::meta().lock().await.touch();

            Ok(true)
        }
    }
}

/// Config file format by the file extension (`TOML` by default).
fn format_of(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("TOML")
        .to_uppercase()
}
