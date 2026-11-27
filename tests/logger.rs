#![cfg(feature = "logger")]

use atoman::{Level, Logger, error, info};

// `Logger::init` installs a global tracing subscriber, so the whole
// lifecycle is checked by a single test (one process per test file).
#[tokio::test]
async fn logger_lifecycle() -> atoman::Result<()> {
    let dir = std::env::temp_dir().join(format!("atoman-test-{}-logger", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    // old files are rotated away, only the newest `max_files` are kept
    std::fs::create_dir_all(&dir)?;
    for i in 0..3 {
        std::fs::write(dir.join(format!("old{i}.log")), "")?;
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    Logger::init(&dir, 2).await?;
    let path = Logger::path().expect("log file path");
    assert!(path.starts_with(&dir));
    assert_eq!(Logger::level(), Level::INFO);

    info!("visible-info");
    error!(code = 7, "visible-error");
    Logger::set_level(Level::ERROR).await;
    assert_eq!(Logger::level(), Level::ERROR);
    info!("hidden-info");
    Logger::flush().await;

    let text = std::fs::read_to_string(&path)?;
    assert!(text.contains("INFO") && text.contains("visible-info"));
    assert!(text.contains("ERROR") && text.contains("visible-error") && text.contains("code=7"));
    assert!(!text.contains("hidden-info"), "filtered by level");

    // filtering helper: all filters must match
    let found = Logger::trace(&["visible".into(), "ERROR".into()]).await?;
    assert_eq!(found.lines().count(), 1);
    assert!(found.contains("visible-error"));

    // rotation kept 2 of the 3 old files, plus the file created by this run
    let logs = std::fs::read_dir(&dir)?
        .filter(|e| e.as_ref().is_ok_and(|e| e.path().extension().is_some_and(|x| x == "log")))
        .count();
    assert_eq!(logs, 3);

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
