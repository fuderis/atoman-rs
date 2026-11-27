pub mod guard;
pub use guard::StateGuard;

use arc_swap::ArcSwap;
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

/// Shared part of a state: a one-permit gate serializing writers
/// and an `ArcSwap` giving lock-free reads.
struct Inner<T> {
    gate: Semaphore,
    swap: ArcSwap<T>,
}

impl<T> Inner<T> {
    fn new(value: T) -> Arc<Self> {
        Arc::new(Self {
            gate: Semaphore::new(1),
            swap: ArcSwap::from_pointee(value),
        })
    }
}

/// Atomic shared state: lock-free reads, serialized copy-on-write updates.
///
/// Can be used in a `static`; the value is created on first access.
/// Cloning a `State` yields a handle to the same value.
pub struct State<T: Clone + Send + Sync + 'static> {
    cell: OnceLock<Arc<Inner<T>>>,
    init: fn() -> T,
}

impl<T: Clone + Send + Sync + 'static> State<T> {
    /// Creates a state whose initial value is produced lazily by `init`.
    pub const fn new(init: fn() -> T) -> Self {
        Self {
            cell: OnceLock::new(),
            init,
        }
    }

    #[inline]
    fn inner(&self) -> &Arc<Inner<T>> {
        self.cell.get_or_init(|| Inner::new((self.init)()))
    }

    /// Waits for exclusive access and returns a write guard.
    pub async fn lock(&self) -> StateGuard<T> {
        let inner = Arc::clone(self.inner());

        // The gate is never closed. The permit is forgotten and handed back
        // by `StateGuard::drop`; nothing awaits between acquiring and wrapping it.
        inner
            .gate
            .acquire()
            .await
            .expect("state gate is never closed")
            .forget();

        let current = inner.swap.load_full();
        StateGuard::new(inner, current)
    }

    /// Sets a new value, waiting for the active guard (if any) to finish.
    pub async fn set(&self, value: T) {
        self.lock().await.replace(value);
    }

    /// Sets a new value from synchronous code.
    ///
    /// Does not wait for an active guard: if one exists, its changes
    /// published later will overwrite this value.
    pub fn blocking_set(&self, value: T) {
        self.inner().swap.store(Arc::new(value));
    }

    /// Returns the current value without any locking.
    #[inline]
    pub fn get(&self) -> Arc<T> {
        self.inner().swap.load_full()
    }

    /// Returns the value after the active guard (if any) has finished.
    pub async fn get_locked(&self) -> Arc<T> {
        let guard = self.lock().await;
        Arc::clone(&guard.current)
    }

    /// Returns a clone of the current value without any locking.
    #[inline]
    pub fn get_cloned(&self) -> T {
        T::clone(&self.get())
    }
}

impl<T: Clone + Send + Sync + 'static> Clone for State<T> {
    fn clone(&self) -> Self {
        let cell = OnceLock::new();
        let _ = cell.set(Arc::clone(self.inner()));
        Self {
            cell,
            init: self.init,
        }
    }
}

impl<T: Default + Clone + Send + Sync + 'static> State<T> {
    /// `const` default, usable in statics.
    pub const fn default() -> Self {
        Self::new(T::default)
    }
}

impl<T: Default + Clone + Send + Sync + 'static> Default for State<T> {
    fn default() -> Self {
        Self::new(T::default)
    }
}

impl<T: Clone + Send + Sync + 'static> From<T> for State<T> {
    fn from(value: T) -> Self {
        let cell = OnceLock::new();
        let _ = cell.set(Inner::new(value));
        Self {
            cell,
            init: || unreachable!("State initialised via From<T>"),
        }
    }
}

impl<T: Clone + Send + Sync + std::fmt::Debug + 'static> std::fmt::Debug for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.get(), f)
    }
}

impl<T: Clone + Send + Sync + std::fmt::Display + 'static> std::fmt::Display for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&*self.get(), f)
    }
}
