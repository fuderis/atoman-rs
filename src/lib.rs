#![doc = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))]
#![allow(clippy::module_inception)]

pub type DynError = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, DynError>;
pub use std::result::Result as StdResult;

mod prelude;

pub mod error;
pub use error::Error;

pub mod flag;
pub use flag::Flag;

pub mod state;
pub use state::{State, StateGuard};

pub mod shared;
pub use shared::{SharedMap, SharedSet};

pub use arc_swap::{self, ArcSwap, ArcSwapAny};
pub use dashmap;

#[cfg(feature = "config")]
pub mod config;
#[cfg(feature = "config")]
pub use config::*;

#[cfg(feature = "logger")]
pub mod logger;
#[cfg(feature = "logger")]
pub use logger::*;

#[cfg(feature = "tracer")]
pub mod tracer;
#[cfg(feature = "tracer")]
pub use tracer::*;
