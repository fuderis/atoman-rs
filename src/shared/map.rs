use dashmap::DashMap;
use std::{hash::Hash, ops::Deref, sync::LazyLock};

/// Concurrent hash map that can live in a `static`.
///
/// A thin lazy wrapper over [`DashMap`]: it is created on first access and
/// dereferences to `DashMap`, so the whole `DashMap` API is available.
///
/// Values are stored as is. If a value needs shared mutation across `.await`,
/// pick the lock yourself, e.g. `SharedMap<K, Arc<tokio::sync::RwLock<V>>>`.
///
/// Never hold a `Ref`/`RefMut` across an `.await` or while touching the same
/// map again: clone the value (or its `Arc`) out and drop the reference first.
pub struct SharedMap<K, V>(LazyLock<DashMap<K, V>>);

impl<K: Eq + Hash, V> SharedMap<K, V> {
    /// Creates an empty map (allocated lazily on first use).
    pub const fn new() -> Self {
        Self(LazyLock::new(DashMap::new))
    }
}

impl<K: Eq + Hash, V> Default for SharedMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> Deref for SharedMap<K, V> {
    type Target = DashMap<K, V>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
