//! Aggregates the Rust modules linked into the main Millennium shared library
//! (and its C++ test binary) into a single staticlib.
//!
//! Linking multiple `staticlib` crates that each bundle Rust std under LTO
//! duplicates std symbols such as `rust_eh_personality`/`EMPTY_PANIC`. This
//! crate links the module crates as `rlib`s so std appears once.

pub use class_remapper_rs::*;
pub use cmdline_parser_rs::*;
pub use css_parser_rs::*;
pub use engine_rs::*;
pub use ipc_framing_rs::*;
pub use mep_json::*;
pub use mep_rs::*;
pub use plugin_resolver_rs::*;
pub use star_codec::*;
pub use update_release_rs::*;
pub use url_policy_rs::*;
pub use zip_path_rs::*;
