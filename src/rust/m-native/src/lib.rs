//! Aggregates the Rust modules linked into the main Millennium shared library
//! (and its C++ test binary) into a single staticlib.
//!
//! Linking multiple `staticlib` crates that each bundle Rust std under LTO
//! duplicates std symbols such as `rust_eh_personality`/`EMPTY_PANIC`. This
//! crate links the module crates as `rlib`s so std appears once.

pub use class_remapper_rs::*;
pub use css_parser_rs::*;
pub use mep_json::*;
pub use star_codec::*;
