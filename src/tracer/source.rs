use super::{Filters, Log, Merger, Pending, log};

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, BufReader},
    sync::RwLock,
    time::sleep,
};

/// Soft limit of the heap size (backpressure threshold).
const MAX_PENDING: usize = 100_000;

/// Configuration settings for monitoring an individual log source.
#[derive(Clone)]
pub struct Source {
    /// Display name of the log source.
    pub name: String,
    /// Path to the directory containing log files.
    pub dir_path: PathBuf,
    /// Whether matched logs from this source should be pushed to the print queue.
    pub print: bool,
    /// If true, skips existing file contents on initial open and reads only new lines.
    pub only_new: bool,
}

impl Source {
    pub fn new(
        name: impl Into<String>,
        dir_path: impl Into<PathBuf>,
        print: bool,
        only_new: bool,
    ) -> Self {
        Self {
            name: name.into(),
            dir_path: dir_path.into(),
            print,
            only_new,
        }
    }
}

/// Per-source reading state: the entry being assembled, timestamps, sequence counter.
pub(super) struct SourceCtx {
    pub idx: usize,
    pub config: Source,
    pub filters: Arc<RwLock<Filters>>,
    pub merger: Arc<Merger>,
    pub buf: String,
    pub last_ts: i64,
    pub seq: u64,
}

impl SourceCtx {
    /// Finishes the current entry: parse, filter, push into the shared heap.
    pub async fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }

        let log = Log::parse(&self.config.name, &self.buf);
        self.buf.clear();

        if let Some(ts) = log.timestamp.as_deref().and_then(parse_ts) {
            self.last_ts = ts;
        }

        let matched = self.filters.read().await.matches(&log);
        if matched {
            self.seq += 1;
            self.merger.push(Pending {
                ts: self.last_ts,
                src: self.idx,
                seq: self.seq,
                at: Instant::now(),
                print: self.config.print,
                log,
            });
        } else {
            self.merger.set_wm(self.idx, self.last_ts);
        }
    }

    /// Keeps one source from running far ahead of the others and bloating memory.
    pub async fn throttle(&self) {
        while self.merger.len() > MAX_PENDING && self.last_ts > self.merger.min_wm() {
            sleep(Duration::from_millis(20)).await;
        }
    }

    /// Feeds one complete line (without line terminator) into the entry assembler.
    pub async fn feed_line(&mut self, line: &str) {
        match log::HEADER_REGEX.captures(line) {
            Some(caps) => {
                let ts = caps.name("time").and_then(|m| parse_ts(m.as_str()));

                // A new header means the previous entry is complete.
                self.flush().await;
                self.throttle().await;
                self.buf.push_str(line);

                // While this entry is unfinished, nothing newer may be printed.
                self.merger.set_wm(self.idx, ts.unwrap_or(self.last_ts));
            }
            None => {
                if !self.buf.is_empty() {
                    self.buf.push('\n');
                }
                self.buf.push_str(line);
            }
        }
    }

    /// Reads everything currently available from `reader`.
    ///
    /// `partial` keeps an unterminated trailing line between calls. With `finalize = false`
    /// an unterminated line is kept for the next poll (the writer may still be mid-line);
    /// with `finalize = true` (file rotated away) it is treated as a complete line.
    ///
    /// Returns `true` if at least one line was consumed.
    pub async fn read_available(
        &mut self,
        reader: &mut BufReader<File>,
        partial: &mut String,
        finalize: bool,
    ) -> bool {
        let mut got_any = false;

        loop {
            let n = reader.read_line(partial).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            if !partial.ends_with('\n') && !finalize {
                break;
            }

            let line = partial.trim_end_matches(['\r', '\n']).to_string();
            partial.clear();
            self.feed_line(&line).await;
            got_any = true;
        }

        if finalize && !partial.is_empty() {
            let line = partial.trim_end_matches(['\r', '\n']).to_string();
            partial.clear();
            self.feed_line(&line).await;
            got_any = true;
        }

        got_any
    }
}

/// Parses a log timestamp into Unix nanoseconds (for ordering). No timezone means UTC.
fn parse_ts(s: &str) -> Option<i64> {
    use chrono::{DateTime, NaiveDateTime};

    let s = s.replacen(' ', "T", 1);

    if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
        return dt.timestamp_nanos_opt();
    }
    if let Ok(dt) = DateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f%z") {
        return dt.timestamp_nanos_opt();
    }
    NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()?
        .and_utc()
        .timestamp_nanos_opt()
}
