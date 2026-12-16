pub mod docs;
pub mod error;
mod ext;
mod meta;
#[cfg(feature = "toml-config")]
mod toml_doc;

pub use docs::{ConfigDocs, DocNode, FieldDoc, VariantDoc, __private};
pub use error::Error as ConfigError;
pub use ext::ConfigExt;
pub use meta::ConfigMeta;

pub use atoman_config::Config;
