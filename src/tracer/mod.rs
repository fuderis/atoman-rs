//! Asynchronous multi-source log tracer with chronologically ordered output.
//!
//! # What it does
//!
//! A [`Tracer`] follows the newest log file in one or more directories (`tail -f` style),
//! parses entries (header + optional multiline continuation), applies [`Filters`],
//! and prints / forwards matching [`Log`]s to a handler.
//!
//! # How ordering works
//!
//! Every source is read by its own task, so without coordination whoever reads fastest
//! prints first (chaos when several files are read from the start with `only_new = false`).
//! To fix that, all sources feed a shared [`Merger`]:
//!
//! 1. **Entry assembly (per source).** A line matching the header regex starts a new entry;
//!    other lines are appended to the current one. An entry is complete when the next header
//!    arrives, or when the source has had no new data for `MULTILINE_IDLE`.
//! 2. **Min-heap by timestamp.** Completed entries go into a shared heap ordered by
//!    `(timestamp, source, seq)`.
//! 3. **Watermarks.** Each source publishes a watermark: "I will not produce anything older
//!    than this". It is the timestamp of the entry being assembled, `i64::MIN` before the
//!    source has started, and `i64::MAX` when it is idle at EOF with nothing buffered.
//! 4. **Merge tick.** Every `MERGE_TICK` the merger releases entries with
//!    `ts <= min(watermarks)` that have also waited at least `HOLD` in the heap
//!    (the "one second batch" for live logs). Released entries are sorted, so both the
//!    printed output and the user handler see them in chronological order.
//! 5. **Backpressure.** A source that runs far ahead of the slowest one is paused while the
//!    heap is larger than `MAX_PENDING`, so reading huge backlogs does not exhaust memory.
//!
//! # Rotation
//!
//! When a newer file appears in a source directory, the old file is first drained to EOF
//! (including a last line without a trailing newline) and its pending entry is flushed,
//! and only then does the tracer switch to the new file.
//!
//! # Assumptions
//!
//! Timestamps are non-decreasing within a single file; timestamps without a timezone are
//! treated as UTC; entries without a parsable timestamp inherit the previous entry's time.

pub(super) mod log;
pub(super) use log::{Log, LogHandler};

pub(super) mod merger;
pub(super) use merger::{Merger, Pending};

pub mod source;
pub use source::Source;

pub mod filters;
pub use filters::Filters;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    fs::{self as tfs, File},
    io::{AsyncSeekExt, BufReader, SeekFrom},
    sync::{RwLock, mpsc},
    task::JoinHandle,
    time::sleep,
};

/// How long to wait for continuation lines when a source has no new data.
const MULTILINE_IDLE: Duration = Duration::from_millis(500);
/// How often the merger checks the heap.
const MERGE_TICK: Duration = Duration::from_millis(200);

/// Asynchronous multi-source log tracing supervisor.
pub struct Tracer {
    filters: Arc<RwLock<Filters>>,
    print_tx: mpsc::UnboundedSender<String>,
    _handles: Vec<JoinHandle<()>>,
}

impl Tracer {
    /// Starts tracing across all provided log sources without a custom handler.
    pub async fn trace(sources: Vec<Source>, poll_interval: Duration, filters: Filters) -> Self {
        Self::trace_with(sources, poll_interval, filters, |_| {}).await
    }

    /// Starts tracing across all provided log sources and invokes `handler` for each matched
    /// `Log`, in chronological order across sources.
    pub async fn trace_with<F>(
        sources: Vec<Source>,
        poll_interval: Duration,
        filters: Filters,
        handler: F,
    ) -> Self
    where
        F: Fn(Log) + Send + Sync + 'static,
    {
        let filters = Arc::new(RwLock::new(filters));
        let handler: LogHandler = Arc::new(handler);
        let (print_tx, mut print_rx) = mpsc::unbounded_channel::<String>();
        let merger = Arc::new(Merger::new(sources.len()));
        let mut handles = Vec::with_capacity(sources.len() + 2);

        // Dedicated print queue worker: the only writer to stdout.
        handles.push(tokio::spawn(async move {
            while let Some(formatted) = print_rx.recv().await {
                println!("{formatted}");
            }
        }));

        // Merger: releases ready entries in chronological order every MERGE_TICK.
        {
            let merger = Arc::clone(&merger);
            let print_tx = print_tx.clone();
            handles.push(tokio::spawn(async move {
                let mut tick = tokio::time::interval(MERGE_TICK);
                loop {
                    tick.tick().await;
                    for p in merger.drain_ready() {
                        if p.print {
                            let _ = print_tx.send(p.log.to_string());
                        }
                        handler(p.log);
                    }
                }
            }));
        }

        for (idx, config) in sources.into_iter().enumerate() {
            let filters = Arc::clone(&filters);
            let merger = Arc::clone(&merger);
            let print_tx = print_tx.clone();

            handles.push(tokio::spawn(async move {
                Self::watch_source(idx, config, poll_interval, filters, merger, print_tx).await;
            }));
        }

        Self {
            filters,
            print_tx,
            _handles: handles,
        }
    }

    /// Replaces active log filtering rules dynamically at runtime.
    pub async fn update_filters(&self, new_filters: Filters) {
        *self.filters.write().await = new_filters;
    }

    /// Enqueues a preformatted string into the serialized print queue.
    pub fn enqueue_print(&self, text: impl Into<String>) {
        let _ = self.print_tx.send(text.into());
    }

    async fn watch_source(
        idx: usize,
        config: Source,
        interval: Duration,
        filters: Arc<RwLock<Filters>>,
        merger: Arc<Merger>,
        print_tx: mpsc::UnboundedSender<String>,
    ) {
        let mut current_file: Option<PathBuf> = None;
        let mut reader: Option<BufReader<File>> = None;
        let mut partial = String::new(); // unterminated trailing line, survives between polls
        let mut last_data = Instant::now();

        let mut ctx = source::SourceCtx {
            idx,
            config,
            filters,
            merger,
            buf: String::new(),
            last_ts: i64::MIN + 1,
            seq: 0,
        };

        if !ctx.config.dir_path.exists() && ctx.config.print {
            let _ = print_tx.send(format!(
                "Directory not found for source {}: {}",
                ctx.config.name,
                ctx.config.dir_path.display()
            ));
        }

        loop {
            if let Some(latest) = Self::find_latest_file(&ctx.config.dir_path).await {
                if current_file.as_ref() != Some(&latest) {
                    // Rotation: fully drain the old file before switching.
                    if let Some(mut old) = reader.take() {
                        ctx.read_available(&mut old, &mut partial, true).await;
                    }
                    ctx.flush().await;
                    partial.clear();

                    if let Ok(file) = File::open(&latest).await {
                        let mut new_reader = BufReader::new(file);

                        if ctx.config.only_new && current_file.is_none() {
                            let _ = new_reader.seek(SeekFrom::End(0)).await;
                        }

                        if ctx.config.print {
                            let _ = print_tx.send(format!(
                                "Tracing file: {bold}{}{rst} {magenta}{}{rst}",
                                ctx.config.name,
                                latest.to_string_lossy(),
                                bold = log::ANSI_BOLD,
                                rst = log::ANSI_RESET,
                                magenta = log::ANSI_MAGENTA
                            ));
                        }

                        reader = Some(new_reader);
                        current_file = Some(latest);
                    }
                }
            }

            if let Some(r) = reader.as_mut() {
                if ctx.read_available(r, &mut partial, false).await {
                    last_data = Instant::now();
                }
            }

            // No new data for long enough => the multiline entry is complete.
            if !ctx.buf.is_empty() && last_data.elapsed() >= MULTILINE_IDLE {
                ctx.flush().await;
            }

            // Caught up to EOF with nothing buffered => this source does not hold the merger back.
            if ctx.buf.is_empty() {
                ctx.merger.set_wm(idx, i64::MAX);
            }

            sleep(interval).await;
        }
    }

    async fn find_latest_file(dir: &Path) -> Option<PathBuf> {
        let mut entries = tfs::read_dir(dir).await.ok()?;
        let mut files = Vec::new();

        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.is_file() {
                files.push(path);
            }
        }

        files.sort();
        files.pop()
    }
}
