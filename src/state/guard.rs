use super::Inner;
use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

/// Exclusive write transaction over a [`State`](super::State), with lazy Copy-On-Write.
///
/// The value is cloned only on the first mutable access. Changes are published
/// on [`sync`](Self::sync) or when the guard is dropped (without an extra clone).
pub struct StateGuard<T: Clone + Send + Sync + 'static> {
    pub(super) inner: Arc<Inner<T>>,
    pub(super) current: Arc<T>,
    data: Option<T>,
    dirty: bool,
    counter: usize,
}

impl<T: Clone + Send + Sync + 'static> StateGuard<T> {
    /// Must be called only right after the gate permit was taken.
    pub(super) fn new(inner: Arc<Inner<T>>, current: Arc<T>) -> Self {
        Self {
            inner,
            current,
            data: None,
            dirty: false,
            counter: 0,
        }
    }

    /// Returns `true` if there are changes not yet published.
    #[inline]
    pub fn is_modified(&self) -> bool {
        self.dirty
    }

    /// Replaces the value without cloning the old one.
    #[inline]
    pub fn replace(&mut self, value: T) {
        self.data = Some(value);
        self.dirty = true;
    }

    /// Discards unpublished changes.
    #[inline]
    pub fn cancel(&mut self) {
        self.data = None;
        self.dirty = false;
    }

    /// Publishes unpublished changes to readers.
    pub fn sync(&mut self) {
        if self.dirty
            && let Some(data) = &self.data
        {
            self.current = Arc::new(data.clone());
            self.inner.swap.store(Arc::clone(&self.current));
            self.dirty = false;
        }
    }

    /// Publishes changes only on every N-th call (`n == 0` means every call).
    pub fn sync_n(&mut self, n: usize) {
        if self.dirty && (n == 0 || self.counter % n == 0) {
            self.sync();
        }
        self.counter += 1;
    }
}

impl<T: Clone + Send + Sync + 'static> Drop for StateGuard<T> {
    fn drop(&mut self) {
        // Publish by move (no clone). The old value is dropped after the gate
        // is released, so a panicking `Drop` of `T` cannot leave it locked.
        let _old = match self.data.take() {
            Some(data) if self.dirty => Some(self.inner.swap.swap(Arc::new(data))),
            _ => None,
        };
        self.inner.gate.add_permits(1);
    }
}

impl<T: Clone + Send + Sync + 'static> Deref for StateGuard<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.data.as_ref().unwrap_or(&*self.current)
    }
}

impl<T: Clone + Send + Sync + 'static> DerefMut for StateGuard<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.dirty = true;
        let current = &self.current;
        self.data.get_or_insert_with(|| T::clone(current))
    }
}

impl<T: Clone + Send + Sync + std::fmt::Debug> std::fmt::Debug for StateGuard<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl<T: Clone + Send + Sync + std::fmt::Display> std::fmt::Display for StateGuard<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&**self, f)
    }
}
