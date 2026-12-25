//! A language-neutral model of API documentation.
//!
//! Extractors for each language (Python, TypeScript, C/C++, Rust) turn
//! source code into [`Item`]s: modules, types, functions and the rest, with
//! their signatures as written and their doc comments. This crate holds
//! what they share:
//!
//! - [`model`]: the items, signatures, parameters and locations.
//! - [`docstring`]: the sections doc comment conventions use (Google,
//!   NumPy, Sphinx field lists, Doxygen and JSDoc / TSDoc tags), split out
//!   of a comment, its text left in its markup, and the tags giving an
//!   item its groups.
//! - [`marks`]: names in text put together from pieces, which become the
//!   links of a signature.
//! - [`index`]: anchors for items, and resolving a name in a scope.
//! - [`pattern`]: patterns of qualified names.
//!
//! It depends on nothing from lsdocs: the lsdocs plugins that generate
//! pages from it (`lsdocs-apidoc-plugin`) are adapters over it.

pub mod docstring;
pub mod index;
pub mod marks;
pub mod model;
pub mod pattern;

pub use docstring::{DocStyle, Docs};
pub use index::{Index, Resolved, anchor};
pub use model::{
    DocNode, DocSpan, Item, ItemKind, Location, Param, ParamKind, RecordedNode, Signature,
    SignatureLink, Visibility, docs_map_of_lines, placeholder, retain,
};
pub use pattern::Pattern;
