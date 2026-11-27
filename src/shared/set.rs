use dashmap::DashSet;
use std::{hash::Hash, ops::Deref, sync::LazyLock};

/// Concurrent hash set that can live in a `static`.
///
/// A thin lazy wrapper over [`DashSet`]: it is created on first access and
/// dereferences to `DashSet`, so the whole `DashSet` API is available.
pub struct SharedSet<T>(LazyLock<DashSet<T>>);

impl<T: Eq + Hash> SharedSet<T> {
    /// Creates an empty set (allocated lazily on first use).
    pub const fn new() -> Self {
        Self(LazyLock::new(DashSet::new))
    }
}

impl<T: Eq + Hash> Default for SharedSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Deref for SharedSet<T> {
    type Target = DashSet<T>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
