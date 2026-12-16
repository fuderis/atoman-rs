#![cfg(feature = "config")]

use atoman::{Config, ConfigExt, Result};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

/// Every global config is a separate type, so each test declares its own.
macro_rules! person {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Config)]
        struct $name {
            name: String,
            age: u32,
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    name: "Bob".into(),
                    age: 23,
                }
            }
        }
    };
}

/// Unique per-test scratch directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("atoman-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

person!(Unsupported);

#[test]
fn unsupported_extension_is_an_error() {
    assert!(Unsupported::parse_as("cfg.yaml", "").is_err());
}

#[cfg(feature = "toml-config")]
mod toml_files {
    use super::*;

    person!(Parsed);
    person!(Persisted);
    person!(Watched);
    person!(Spawned);

    #[test]
    fn parse_toml() {
        let cfg = Parsed::parse_as("p.toml", "name = \"Al\"\nage = 5").unwrap();
        assert_eq!((cfg.name.as_str(), cfg.age), ("Al", 5));
        assert!(Parsed::parse_as("p.toml", "age = \"x\"").is_err());
    }

    #[tokio::test]
    async fn creates_default_then_persists_changes() -> Result<()> {
        let dir = TempDir::new("toml-persist");
        let path = dir.file("nested/person.toml");

        // missing file (and its parent dir) is created with defaults
        Persisted::init(&path).await?;
        assert_eq!(*Persisted::get(), Persisted::default());
        assert!(path.exists());
        assert_eq!(Persisted::path(), path);

        {
            let mut cfg = Persisted::lock().await;
            cfg.age = 30;
            cfg.save().await?;
        }
        assert_eq!(Persisted::get().age, 30);

        // no leftover temp file after the atomic write
        assert!(!path.with_extension("toml.tmp").exists());
        assert_eq!(Persisted::read().await?.age, 30);
        assert_eq!(Persisted::load(&path).await?.age, 30);
        Ok(())
    }

    #[tokio::test]
    async fn detects_external_changes() -> Result<()> {
        let dir = TempDir::new("toml-check");
        let path = dir.file("person.toml");

        Watched::init(&path).await?;
        assert!(!Watched::check(0).await?, "nothing changed yet");
        assert!(!Watched::update().await?);

        // `check` throttles by interval: a huge one skips the file system
        tokio::time::sleep(Duration::from_millis(50)).await;
        std::fs::write(&path, "name = \"Eve\"\nage = 41\n")?;
        assert!(!Watched::check(60_000).await?);

        assert!(Watched::check(0).await?);
        assert!(Watched::update().await?);
        assert_eq!((Watched::get().name.as_str(), Watched::get().age), ("Eve", 41));
        assert!(!Watched::update().await?, "already up to date");
        Ok(())
    }

    #[tokio::test]
    async fn futures_are_send() -> Result<()> {
        let dir = TempDir::new("toml-send");
        let path = dir.file("person.toml");

        // compile-time check: the API can be used from spawned tasks
        tokio::spawn(async move {
            Spawned::init(&path).await?;
            Spawned::lock().await.save().await?;
            Spawned::update().await?;
            Ok::<_, atoman::Error>(())
        })
        .await??;
        Ok(())
    }
}

#[cfg(feature = "json-config")]
mod json_files {
    use super::*;

    person!(JsonPerson);

    #[tokio::test]
    async fn json_roundtrip() -> Result<()> {
        let dir = TempDir::new("json-roundtrip");
        let path = dir.file("person.json");

        JsonPerson::init(&path).await?;
        {
            let mut cfg = JsonPerson::lock().await;
            cfg.name = "Ann".into();
            cfg.save().await?;
        }

        assert_eq!(JsonPerson::read().await?.name, "Ann");
        Ok(())
    }
}

#[cfg(feature = "toml-config")]
mod toml_docs {
    use super::*;

    /// Log verbosity.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Config)]
    #[serde(rename_all = "lowercase")]
    enum Level {
        /// Everything.
        Debug,
        /// Only important things.
        Info,
    }

    /// Network section.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Config)]
    #[config(nested)]
    struct Net {
        /// Listen port.
        port: u16,
        #[serde(rename = "bind-addr")]
        /// Address to bind.
        addr: String,
    }

    /// Application settings.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Config)]
    struct App {
        /// Display name.
        ///
        /// Shown in the UI.
        name: String,
        no_doc: u8,
        /// Verbosity of the logs.
        level: Level,
        net: Net,
        /// Optional nested section.
        opt: Option<Net>,
    }

    impl Default for App {
        fn default() -> Self {
            Self {
                name: "x".into(),
                no_doc: 1,
                level: Level::Info,
                net: Net {
                    port: 80,
                    addr: "0.0.0.0".into(),
                },
                opt: Some(Net {
                    port: 81,
                    addr: "::".into(),
                }),
            }
        }
    }

    #[tokio::test]
    async fn writes_and_keeps_doc_comments() -> Result<()> {
        let dir = TempDir::new("toml-docs");
        let path = dir.file("app.toml");

        App::init(&path).await?;
        let text = std::fs::read_to_string(&path)?;

        assert!(text.starts_with(
            "# Application settings.\n\n# Display name.\n#\n# Shown in the UI.\nname"
        ));
        assert!(text.contains(
            "# Verbosity of the logs.\n#\n# Possible values:\n#   - \"debug\": Everything.\n#   - \"info\": Only important things.\nlevel = \"info\""
        ));
        assert!(text.contains(
            "# Network section.\n[net]\n# Listen port.\nport = 80\n\n# Address to bind.\nbind-addr"
        ));
        assert!(text.contains("# Optional nested section.\n[opt]"));

        // user edits a comment and adds one; then the config is saved again
        let edited = text
            .replace("# Listen port.", "# MY PORT NOTE")
            .replace("no_doc = 1", "# mine\nno_doc = 1 # inline");
        tokio::time::sleep(Duration::from_millis(50)).await;
        std::fs::write(&path, edited)?;

        assert!(App::update().await?);
        {
            let mut cfg = App::lock().await;
            cfg.net.port = 8080;
            cfg.save().await?;
        }

        let text2 = std::fs::read_to_string(&path)?;
        assert!(text2.contains("# MY PORT NOTE\nport = 8080"));
        assert!(!text2.contains("# Listen port."));
        assert!(text2.contains("# mine\nno_doc = 1 # inline"));
        assert!(text2.starts_with("# Application settings."));
        assert_eq!(App::read().await?.net.port, 8080);
        Ok(())
    }
}
