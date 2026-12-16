//! TOML rendering with comments: doc comments from code + comments already present in the file.

use super::{ConfigError, DocNode, docs::describe};
use serde::{Serialize, ser::Error as _};
use toml_edit::{DocumentMut, Item, RawString, Table};

/// Serializes `data` to TOML.
///
/// * comments of the `old` file contents are kept (above keys / tables, after values, at the end);
/// * keys that have no comment there get the doc comment from `docs`.
pub(crate) fn render<T: Serialize>(
    data: &T,
    old: Option<&str>,
    docs: Option<&DocNode>,
) -> Result<String, ConfigError> {
    let err = |e: String| ConfigError::TomlSerializeError(Box::new(toml::ser::Error::custom(e)));

    let text = toml::to_string_pretty(data).map_err(|e| ConfigError::TomlSerializeError(e.into()))?;
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| err(e.to_string()))?;

    // an unparsable old file has nothing to preserve
    let old_doc = old.and_then(|s| s.parse::<DocumentMut>().ok());

    let header = docs.map(|d| d.doc.as_str()).unwrap_or("");
    decorate(doc.as_table_mut(), old_doc.as_ref().map(|d| d.as_table()), docs, Some(header));

    // comments at the end of the file
    if let Some(old) = &old_doc
        && let Some(trailing) = old.trailing().as_str()
        && trailing.contains('#')
    {
        doc.set_trailing(trailing.to_owned());
    }

    Ok(doc.to_string())
}


fn decorate(new: &mut Table, old: Option<&Table>, docs: Option<&DocNode>, header: Option<&str>) {
    let fields = docs.map(DocNode::flat_fields).unwrap_or_default();
    let keys: Vec<String> = new.iter().map(|(k, _)| k.to_owned()).collect();

    for (idx, key) in keys.iter().enumerate() {
        let field = fields.iter().find(|f| f.key == *key).copied();
        let child_docs = field.and_then(|f| f.node.as_ref());

        // fresh comment from the code (the type doc goes above the very first key)
        let mut fresh = String::new();
        if idx == 0
            && let Some(header) = header
            && !header.is_empty()
        {
            fresh.push_str(&block(header));
            fresh.push('\n');
        }
        if let Some(field) = field {
            let text = describe(&field.doc, field.node.as_ref());
            if !text.is_empty() {
                fresh.push_str(&block(&text));
            }
        }

        let old_pair = old.and_then(|t| t.get_key_value(key));

        // table: `[key]`
        if new.get(key).is_some_and(Item::is_table) {
            let old_table = old_pair.and_then(|(_, i)| i.as_table());
            let chosen = old_table
                .and_then(|t| comment_part(t.decor().prefix()))
                .unwrap_or(fresh);

            let table = new.get_mut(key).and_then(Item::as_table_mut).unwrap();
            if !chosen.is_empty() {
                let blank = table.decor().prefix().and_then(RawString::as_str).unwrap_or("").to_owned();
                // an implicit table has no header to put the comment on
                table.set_implicit(false);
                table.decor_mut().set_prefix(format!("{blank}{chosen}"));
            }

            decorate(table, old_table, child_docs, None);
        }
        // `key = value`
        else if new.get(key).is_some_and(Item::is_value) {
            let old_key_prefix = old_pair.and_then(|(k, _)| comment_part(k.leaf_decor().prefix()));
            let old_suffix = old_pair
                .and_then(|(_, i)| i.as_value())
                .and_then(|v| v.decor().suffix())
                .and_then(RawString::as_str)
                .filter(|s| s.contains('#'))
                .map(str::to_owned);

            let chosen = old_key_prefix.unwrap_or(fresh);
            if !chosen.is_empty() {
                let sep = if idx > 0 { "\n" } else { "" };
                if let Some(mut k) = new.key_mut(key) {
                    k.leaf_decor_mut().set_prefix(format!("{sep}{chosen}"));
                }
            }
            if let Some(suffix) = old_suffix
                && let Some(value) = new.get_mut(key).and_then(Item::as_value_mut)
            {
                value.decor_mut().set_suffix(suffix);
            }
        }
    }
}

/// `text` as comment lines.
fn block(text: &str) -> String {
    text.split('\n')
        .map(|l| if l.is_empty() { "#\n".to_owned() } else { format!("# {l}\n") })
        .collect()
}

/// The part of a decor prefix from the first comment line on (None if there are no comments).
fn comment_part(raw: Option<&RawString>) -> Option<String> {
    let s = raw?.as_str()?;
    if !s.contains('#') {
        return None;
    }

    let mut rest = s;
    while let Some(pos) = rest.find('\n') {
        if rest[..pos].trim().is_empty() {
            rest = &rest[pos + 1..];
        } else {
            break;
        }
    }
    Some(rest.to_owned())
}
