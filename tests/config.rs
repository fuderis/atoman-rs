#![cfg(feature = "config")]

use atoman::{Config, Result};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Person {
    name: String,
    age: u32,
}

impl Default for Person {
    fn default() -> Self {
        Self {
            name: "Bob".into(),
            age: 23,
        }
    }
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

#[test]
fn unsupported_extension_is_an_error() {
    assert!(Config::<Person>::parse("cfg.yaml", "").is_err());
}

#[cfg(feature = "toml-config")]
mod toml_files {
    use super::*;

    #[test]
    fn parse_toml() {
        let cfg = Config::<Person>::parse("p.toml", "name = \"Al\"\nage = 5").unwrap();
        assert_eq!(cfg.name, "Al");
        assert_eq!(cfg.age, 5);
        assert!(Config::<Person>::parse("p.toml", "age = \"x\"").is_err());
    }

    #[tokio::test]
    async fn creates_default_then_persists_changes() -> Result<()> {
        let dir = TempDir::new("toml-persist");
        let path = dir.file("nested/person.toml");

        // missing file (and its parent dir) is created with defaults
        let mut cfg = Config::<Person>::new(&path).await?;
        assert_eq!(*cfg, Person::default());
        assert!(path.exists());
        assert_eq!(cfg.path(), &path);

        cfg.age = 30;
        cfg.save().await?;

        // no leftover temp file after the atomic write
        assert!(!path.with_extension("toml.tmp").exists());
        assert_eq!(Config::<Person>::read(&path).await?.age, 30);
        assert_eq!(Config::<Person>::new(&path).await?.age, 30);
        Ok(())
    }

    #[tokio::test]
    async fn detects_external_changes() -> Result<()> {
        let dir = TempDir::new("toml-check");
        let path = dir.file("person.toml");

        let mut cfg = Config::<Person>::new(&path).await?;
        assert!(!cfg.check(0).await?, "nothing changed yet");

        // `check` throttles by interval: a huge one skips the file system
        tokio::time::sleep(Duration::from_millis(50)).await;
        std::fs::write(&path, "name = \"Eve\"\nage = 41\n")?;
        assert!(!cfg.check(60_000).await?);

        assert!(cfg.check(0).await?);
        assert!(cfg.update().await?);
        assert_eq!((cfg.name.as_str(), cfg.age), ("Eve", 41));
        Ok(())
    }
}

#[cfg(feature = "json-config")]
mod json_files {
    use super::*;

    #[tokio::test]
    async fn json_roundtrip() -> Result<()> {
        let dir = TempDir::new("json-roundtrip");
        let path = dir.file("person.json");

        let mut cfg = Config::<Person>::new(&path).await?;
        cfg.name = "Ann".into();
        cfg.save().await?;

        assert_eq!(Config::<Person>::read(&path).await?.name, "Ann");
        Ok(())
    }
}
