#![cfg(feature = "tracer")]

use atoman::tracer::{Filters, Log, Source, Tracer};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{Instant, sleep};

fn log(message: &str, params: &[(&str, &str)]) -> Log {
    Log {
        source: "test".into(),
        timestamp: None,
        level: None,
        span: None,
        sublevel: None,
        message: message.into(),
        parameters: params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<HashMap<_, _>>(),
    }
}

#[test]
fn empty_filters_match_everything() {
    assert!(Filters::default().matches(&log("anything", &[])));
}

#[test]
fn key_value_filters() {
    let f = Filters::new(&[], &[("uid", "342")]);
    assert!(f.matches(&log("x", &[("uid", "342")])));
    assert!(!f.matches(&log("x", &[("uid", "741")])));
    // also found inside the message text
    assert!(f.matches(&log("user uid=342 logged in", &[])));
    assert!(f.matches(&log(r#"{"uid":"342"}"#, &[])));
    assert!(!f.matches(&log("nothing here", &[])));
}

#[test]
fn regex_filters_must_all_match_and_bad_patterns_are_skipped() {
    let f = Filters::new(&["^hello", "world$", "("], &[]);
    assert!(f.matches(&log("hello big world", &[])));
    assert!(!f.matches(&log("hello there", &[])));
}

#[test]
fn has_params_checks_all_pairs() {
    let l = log("x", &[("a", "1"), ("b", "2")]);
    assert!(l.has_params(&[("a".into(), "1".into()), ("b".into(), "2".into())]));
    assert!(!l.has_params(&[("a".into(), "1".into()), ("b".into(), "3".into())]));
}

#[tokio::test]
async fn traces_a_log_directory() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("atoman-test-{}-tracer", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // The last entry is only emitted once the next header (or file) shows up,
    // so a trailing entry closes the one before it.
    std::fs::write(
        dir.join("a.log"),
        "2026-01-01T00:00:00Z INFO [handle{uid=342}] first\n\
         2026-01-01T00:00:01Z INFO [handle{uid=741}] second\n\
         2026-01-01T00:00:02Z WARN [handle{uid=342}] third\n  continued\n\
         2026-01-01T00:00:03Z INFO trailer\n",
    )
    .unwrap();

    let seen = Arc::new(Mutex::new(Vec::<Log>::new()));
    let sink = Arc::clone(&seen);

    let tracer = Tracer::trace_with(
        vec![Source::new("app", &dir, false, false)],
        Duration::from_millis(20),
        Filters::new(&[], &[("uid", "342")]),
        move |log| sink.lock().unwrap().push(log),
    )
    .await;

    let deadline = Instant::now() + Duration::from_secs(5);
    while seen.lock().unwrap().len() < 2 && Instant::now() < deadline {
        sleep(Duration::from_millis(20)).await;
    }
    // give a wrong extra match the chance to show up
    sleep(Duration::from_millis(100)).await;

    let logs = seen.lock().unwrap().clone();
    assert_eq!(logs.len(), 2, "uid=741 must be filtered out: {logs:?}");

    assert_eq!(logs[0].source, "app");
    assert_eq!(logs[0].level.as_deref(), Some("INFO"));
    assert_eq!(logs[0].timestamp.as_deref(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(logs[0].span.as_ref().unwrap().span, "handle");
    assert_eq!(logs[0].message, "first");

    assert_eq!(logs[1].level.as_deref(), Some("WARN"));
    assert!(logs[1].message.starts_with("third") && logs[1].message.contains("continued"));

    // filters can be swapped while running
    tracer.update_filters(Filters::default()).await;

    let _ = std::fs::remove_dir_all(&dir);
}
