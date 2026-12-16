//! Doc comments of config types, captured by `#[derive(Config)]`.

use std::marker::PhantomData;

/// Doc comments of a struct / enum and its fields (variants).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocNode {
    /// Doc comment of the type itself.
    pub doc: String,
    /// Named fields of a struct (in declaration order).
    pub fields: Vec<FieldDoc>,
    /// Unit variants of an enum.
    pub variants: Vec<VariantDoc>,
}

/// Doc comment of a struct field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldDoc {
    /// Key in the file (with serde renames applied).
    pub key: String,
    /// Doc comment of the field.
    pub doc: String,
    /// `#[serde(flatten)]`: the fields of `node` live at the parent level.
    pub flatten: bool,
    /// Docs of the field type (if it implements [`ConfigDocs`]).
    pub node: Option<DocNode>,
}

/// Doc comment of an enum variant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariantDoc {
    /// Value in the file (with serde renames applied).
    pub name: String,
    /// Doc comment of the variant.
    pub doc: String,
}

/// Types that know their doc comments (implemented by `#[derive(Config)]`).
pub trait ConfigDocs {
    /// Returns doc comments of the type.
    fn config_docs() -> DocNode;
}

// `Option<T>` / `Box<T>` are serialized as `T`
impl<T: ConfigDocs> ConfigDocs for Option<T> {
    fn config_docs() -> DocNode {
        T::config_docs()
    }
}

impl<T: ConfigDocs> ConfigDocs for Box<T> {
    fn config_docs() -> DocNode {
        T::config_docs()
    }
}

impl DocNode {
    /// Creates a node with a type doc.
    pub fn new(doc: impl Into<String>) -> Self {
        Self {
            doc: doc.into(),
            ..Self::default()
        }
    }

    /// Fields as they appear in the file: `#[serde(flatten)]` ones are expanded.
    pub fn flat_fields(&self) -> Vec<&FieldDoc> {
        let mut out = Vec::new();
        for field in &self.fields {
            match (&field.node, field.flatten) {
                (Some(node), true) => out.extend(node.flat_fields()),
                (_, true) => {}
                _ => out.push(field),
            }
        }
        out
    }
}

/// Text of the comment for a key: the field doc (or the type doc if the field has none),
/// followed by the list of values if the type is an enum.
#[cfg(feature = "toml-config")]
pub(crate) fn describe(field_doc: &str, node: Option<&DocNode>) -> String {
    let mut text = match (field_doc.is_empty(), node) {
        (true, Some(node)) => node.doc.clone(),
        _ => field_doc.to_owned(),
    };

    if let Some(node) = node
        && !node.variants.is_empty()
    {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str("Possible values:");

        for variant in &node.variants {
            text.push_str(&format!("\n  - \"{}\"", variant.name));
            if !variant.doc.is_empty() {
                text.push_str(&format!(": {}", variant.doc.replace('\n', " ")));
            }
        }
    }

    text
}

/// Not a public API: autoref specialization used by the macros.
///
/// `(&Probe::<T>::new()).__atoman_docs()` gives `Some(docs)` if `T: ConfigDocs`, else `None`.
#[doc(hidden)]
pub mod __private {
    use super::{ConfigDocs, DocNode, PhantomData};

    pub struct Probe<T>(PhantomData<T>);

    impl<T> Probe<T> {
        pub fn new() -> Self {
            Self(PhantomData)
        }
    }

    pub trait ViaDocs {
        fn __atoman_docs(&self) -> Option<DocNode>;
    }

    impl<T: ConfigDocs> ViaDocs for Probe<T> {
        fn __atoman_docs(&self) -> Option<DocNode> {
            Some(T::config_docs())
        }
    }

    pub trait ViaNone {
        fn __atoman_docs(&self) -> Option<DocNode>;
    }

    impl<T> ViaNone for &Probe<T> {
        fn __atoman_docs(&self) -> Option<DocNode> {
            None
        }
    }
}
