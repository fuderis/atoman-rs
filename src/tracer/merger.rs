use super::Log;

use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// How long an entry sits in the heap before printing (lets other sources catch up).
const HOLD: Duration = Duration::from_secs(1);

/// A completed entry waiting in the merge heap.
pub struct Pending {
    pub ts: i64,
    pub src: usize,
    pub seq: u64,
    pub at: Instant,
    pub print: bool,
    pub log: Log,
}

impl Pending {
    fn key(&self) -> (i64, usize, u64) {
        (self.ts, self.src, self.seq)
    }
}

impl PartialEq for Pending {
    fn eq(&self, o: &Self) -> bool {
        self.key() == o.key()
    }
}
impl Eq for Pending {}
impl PartialOrd for Pending {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Pending {
    fn cmp(&self, o: &Self) -> Ordering {
        self.key().cmp(&o.key())
    }
}

pub struct MergerInner {
    pub heap: BinaryHeap<Reverse<Pending>>,
    /// Per-source watermark: `i64::MIN` = not started yet, `i64::MAX` = idle at EOF.
    pub wm: Vec<i64>,
}

/// Merges entries from all sources into one chronological stream.
pub struct Merger {
    pub inner: Mutex<MergerInner>,
}

impl Merger {
    pub fn new(sources: usize) -> Self {
        Self {
            inner: Mutex::new(MergerInner {
                heap: BinaryHeap::new(),
                wm: vec![i64::MIN; sources],
            }),
        }
    }

    pub fn push(&self, p: Pending) {
        let mut g = self.inner.lock().unwrap();
        g.wm[p.src] = p.ts;
        g.heap.push(Reverse(p));
    }

    pub fn set_wm(&self, src: usize, wm: i64) {
        self.inner.lock().unwrap().wm[src] = wm;
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().heap.len()
    }

    pub fn min_wm(&self) -> i64 {
        let g = self.inner.lock().unwrap();
        g.wm.iter().copied().min().unwrap_or(i64::MAX)
    }

    /// Pops everything that is safe to print, in ascending time order.
    pub fn drain_ready(&self) -> Vec<Pending> {
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let limit = inner.wm.iter().copied().min().unwrap_or(i64::MAX);
        let now = Instant::now();
        let mut out = Vec::new();

        while let Some(Reverse(top)) = inner.heap.peek() {
            if top.ts > limit || now.duration_since(top.at) < HOLD {
                break;
            }
            if let Some(Reverse(p)) = inner.heap.pop() {
                out.push(p);
            }
        }

        out
    }
}
