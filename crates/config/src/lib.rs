use heck::{
    ToKebabCase, ToLowerCamelCase, ToShoutyKebabCase, ToShoutySnakeCase, ToSnakeCase,
    ToUpperCamelCase,
};
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Attribute, Data, DeriveInput, Expr, Fields, Lit, LitStr, Meta, Token, token,
    ext::IdentExt, meta::ParseNestedMeta, parse_macro_input,
};

/// Derives a global, file-backed config.
///
/// On a struct it implements `atoman::ConfigExt` (reading / writing / checking the file are
/// the default methods of the trait) and adds the global state API:
/// `init(path)`, `get()` and `lock()`.
///
/// Doc comments of the type and its fields are captured too and written into the config
/// file as `#` comments (TOML only). The derive also implements `atoman::ConfigDocs`, so:
///
/// * on an enum it captures only the docs (use it for the enums used in config fields);
/// * on a nested struct add `#[config(nested)]`: only the docs are captured, no global state.
///
/// Respects `#[serde(rename, rename_all, skip, skip_serializing, flatten)]`.
#[proc_macro_derive(Config, attributes(config))]
pub fn derive_config(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);

    match config_impl(&input) {
        Ok(ts) => ts.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

fn config_impl(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let docs = docs_impl(input)?;

    // enums and nested structs are only a part of some config
    if is_nested(&input.attrs)? || !matches!(input.data, Data::Struct(_)) {
        return Ok(docs);
    }

    // statics can't be generic
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "a global config can't be generic (use `#[config(nested)]` for a part of a config)",
        ));
    }

    let name = &input.ident;

    Ok(quote! {
        // doc comments of the structure and its fields
        #docs

        const _: () = {
            // global state of the config & metadata of its file
            static STATE: ::atoman::State<#name> = ::atoman::State::default();
            static META: ::atoman::State<::atoman::ConfigMeta> = ::atoman::State::default();

            // file work is implemented by default in the trait
            impl ::atoman::ConfigExt for #name {
                fn state() -> &'static ::atoman::State<Self> {
                    &STATE
                }

                fn meta() -> &'static ::atoman::State<::atoman::ConfigMeta> {
                    &META
                }
            }

            // initialization & state access
            impl #name {
                /// Reads the config file (or creates it with defaults) & initializes the global state.
                pub async fn init<P>(file_path: P) -> ::std::result::Result<(), ::atoman::Error>
                where
                    P: ::std::convert::AsRef<::std::path::Path> + ::std::marker::Send,
                {
                    let path = file_path.as_ref().to_path_buf();

                    let value = <Self as ::atoman::ConfigExt>::load(&path).await?;
                    META.set(::atoman::ConfigMeta::new(path)).await;
                    STATE.set(value).await;

                    Ok(())
                }

                /// Returns the global instance (lock-free, zero-copy).
                pub fn get() -> ::std::sync::Arc<Self> {
                    STATE.get()
                }

                /// Returns the global state guard (changes are published on drop).
                pub async fn lock() -> ::atoman::StateGuard<Self> {
                    STATE.lock().await
                }
            }
        };
    })
}

/// Is the type marked with `#[config(nested)]`.
fn is_nested(attrs: &[Attribute]) -> syn::Result<bool> {
    let mut nested = false;

    for attr in attrs {
        if attr.path().is_ident("config") {
            attr.parse_nested_meta(|m| {
                if m.path.is_ident("nested") {
                    nested = true;
                    Ok(())
                } else {
                    Err(m.error("unknown config attribute, expected `nested`"))
                }
            })?;
        }
    }

    Ok(nested)
}

/// Generates `impl ConfigDocs` for the type.
fn docs_impl(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let ident = &input.ident;
    let (ig, tg, wc) = input.generics.split_for_impl();

    let doc = doc_of(&input.attrs);
    let container = serde_of(&input.attrs);
    let rename_all = container.rename_all.as_deref();

    let mut pushes = Vec::new();

    match &input.data {
        Data::Struct(s) => {
            // only named fields have keys in a file
            if let Fields::Named(named) = &s.fields {
                for field in &named.named {
                    let serde = serde_of(&field.attrs);
                    if serde.skip {
                        continue;
                    }

                    let key = key_name(
                        &field.ident.as_ref().unwrap().unraw().to_string(),
                        serde.rename,
                        rename_all,
                    );
                    let fdoc = doc_of(&field.attrs);
                    let ty = &field.ty;
                    let flatten = serde.flatten;

                    pushes.push(quote! {
                        node.fields.push(::atoman::FieldDoc {
                            key: ::std::string::String::from(#key),
                            doc: ::std::string::String::from(#fdoc),
                            flatten: #flatten,
                            // `None` if the field type doesn't implement `ConfigDocs`
                            node: {
                                use ::atoman::__private::{Probe, ViaDocs, ViaNone};
                                (&Probe::<#ty>::new()).__atoman_docs()
                            },
                        });
                    });
                }
            }
        }
        Data::Enum(e) => {
            for variant in &e.variants {
                let serde = serde_of(&variant.attrs);

                // only unit variants are serialized as plain strings
                if serde.skip || !matches!(variant.fields, Fields::Unit) {
                    continue;
                }

                let name = key_name(&variant.ident.unraw().to_string(), serde.rename, rename_all);
                let vdoc = doc_of(&variant.attrs);

                pushes.push(quote! {
                    node.variants.push(::atoman::VariantDoc {
                        name: ::std::string::String::from(#name),
                        doc: ::std::string::String::from(#vdoc),
                    });
                });
            }
        }
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "ConfigDocs doesn't support unions",
            ));
        }
    }

    Ok(quote! {
        impl #ig ::atoman::ConfigDocs for #ident #tg #wc {
            fn config_docs() -> ::atoman::DocNode {
                #[allow(unused_mut)]
                let mut node = ::atoman::DocNode::new(#doc);
                #(#pushes)*
                node
            }
        }
    })
}

/// Collects `///` lines into a single string (lines are joined by `\n`).
fn doc_of(attrs: &[Attribute]) -> String {
    let mut lines: Vec<String> = Vec::new();

    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let Meta::NameValue(nv) = &attr.meta
            && let Expr::Lit(el) = &nv.value
            && let Lit::Str(s) = &el.lit
        {
            for line in s.value().split('\n') {
                lines.push(line.strip_prefix(' ').unwrap_or(line).trim_end().to_owned());
            }
        }
    }

    // trim empty lines around
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let start = lines.iter().take_while(|l| l.is_empty()).count();

    lines[start..].join("\n")
}

/// Serde attributes that affect serialized names.
#[derive(Default)]
struct Serde {
    rename: Option<String>,
    rename_all: Option<String>,
    skip: bool,
    flatten: bool,
}

fn serde_of(attrs: &[Attribute]) -> Serde {
    let mut out = Serde::default();

    for attr in attrs {
        if !attr.path().is_ident("serde") {
            continue;
        }
        // unknown / malformed serde attributes are serde's business, not ours
        let _ = attr.parse_nested_meta(|m| {
            if m.path.is_ident("rename") {
                out.rename = serialize_str(&m)?.or(out.rename.take());
            } else if m.path.is_ident("rename_all") {
                out.rename_all = serialize_str(&m)?.or(out.rename_all.take());
            } else if m.path.is_ident("skip") || m.path.is_ident("skip_serializing") {
                out.skip = true;
            } else if m.path.is_ident("flatten") {
                out.flatten = true;
            } else {
                skip_meta(&m)?;
            }
            Ok(())
        });
    }

    out
}

/// Parses `= "x"` or `(serialize = "x", deserialize = "y")`, returns the serialize name.
fn serialize_str(m: &ParseNestedMeta) -> syn::Result<Option<String>> {
    if m.input.peek(Token![=]) {
        let s: LitStr = m.value()?.parse()?;
        Ok(Some(s.value()))
    } else if m.input.peek(token::Paren) {
        let mut res = None;
        m.parse_nested_meta(|i| {
            if i.path.is_ident("serialize") {
                let s: LitStr = i.value()?.parse()?;
                res = Some(s.value());
            } else {
                skip_meta(&i)?;
            }
            Ok(())
        })?;
        Ok(res)
    } else {
        Ok(None)
    }
}

/// Consumes the value of an unknown attribute.
fn skip_meta(m: &ParseNestedMeta) -> syn::Result<()> {
    if m.input.peek(Token![=]) {
        let _: Expr = m.value()?.parse()?;
    } else if m.input.peek(token::Paren) {
        let content;
        syn::parenthesized!(content in m.input);
        let _: TokenStream2 = content.parse()?;
    }
    Ok(())
}

/// Serialized name of a field / variant.
fn key_name(ident: &str, rename: Option<String>, rename_all: Option<&str>) -> String {
    if let Some(name) = rename {
        return name;
    }

    match rename_all {
        Some("lowercase") => ident.to_lowercase(),
        Some("UPPERCASE") => ident.to_uppercase(),
        Some("PascalCase") => ident.to_upper_camel_case(),
        Some("camelCase") => ident.to_lower_camel_case(),
        Some("snake_case") => ident.to_snake_case(),
        Some("SCREAMING_SNAKE_CASE") => ident.to_shouty_snake_case(),
        Some("kebab-case") => ident.to_kebab_case(),
        Some("SCREAMING-KEBAB-CASE") => ident.to_shouty_kebab_case(),
        _ => ident.to_owned(),
    }
}
