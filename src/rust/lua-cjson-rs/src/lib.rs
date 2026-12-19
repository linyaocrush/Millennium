//! Rust port of Millennium's Lua CJSON fork (`src/lua_host/api/json.c`).
//!
//! The crate is compiled as a `staticlib` named `lua_cjson_rs` and exports the
//! original C symbols:
//!
//! - [`luaopen_cjson`]: build and return the `cjson` module table.
//! - [`luaopen_cjson_safe`]: build and return the `cjson.safe` module table,
//!   whose `encode`/`decode` wrappers return `nil, error` on runtime errors.
//!
//! No LuaJIT library is linked from Cargo. The Lua C API is declared by hand as
//! `extern "C"` symbols in `lua_ffi.rs`; the final executable (the Lua host or
//! test binary) supplies them. Number formatting and parsing use the platform C
//! runtime (`snprintf`, `strtod`, `strtoll`) to preserve exact lua-cjson output.
//!
//! # Memory ownership
//!
//! Each module instance owns a `Box<Config>` stored behind a Lua full userdata;
//! a `__gc` metamethod drops the box. Strings/numbers passed to Lua are copied
//! into Lua-owned values via `lua_pushlstring`; no Rust allocation escapes to
//! the caller. Errors use Lua's error mechanism (`luaL_argerror`/`luaL_error`),
//! matching the original longjmp behavior; internal Rust errors are collected
//! and raised only after local Rust buffers have been dropped. Every Lua C
//! entry point is wrapped in `catch_unwind` so a Rust panic cannot unwind across
//! the C ABI.
//!
//! # Thread safety
//!
//! A `lua_State` must only be used from one thread at a time, as with any Lua
//! library. Configurations are per module instance/state. Two pieces of state
//! mirror process-wide globals in the original C implementation and are shared
//! across states: the cached locale decimal point and the `char2escape['/']`
//! escape toggle updated by `encode_escape_forward_slash`. They are stored in
//! atomics here so concurrent states do not race.
//!
//! # 32-bit compatibility
//!
//! No SIMD is used and no external crates beyond `m-ffi` (path dependency) are
//! required. Pointer-size-sensitive masks follow the original `LONG_MAX`
//! condition (`LP64` Unix masks to 47 bits; Windows/32-bit are identity).

use core::ffi::c_int;

// Kept as a declared dependency per the crate template; the Lua C API port
// raises errors through LuaJIT directly rather than m-ffi status codes.
#[allow(unused_imports)]
use m_ffi::M_OK as _;

/// Opaque Lua state handle. Only ever passed around by pointer.
#[allow(non_camel_case_types)]
pub struct lua_State
{
    _private: [u8; 0],
}

#[allow(unused_macros)]
#[macro_use]
mod macros
{
    /// Wrap an `inner_*` Lua C function with the panic guard.
    macro_rules! lua_callback {
        ($wrapper:ident, $inner:ident) => {
            pub unsafe extern "C" fn $wrapper(l: *mut $crate::lua_State) -> core::ffi::c_int
            {
                $crate::runtime::guard_lua(l, || unsafe { $inner(l) })
            }
        };
    }
}

mod pure;
#[cfg(not(test))]
mod lua_ffi;
#[cfg(not(test))]
mod api;
#[cfg(not(test))]
mod config;
#[cfg(not(test))]
mod decode;
#[cfg(not(test))]
mod encode;
#[cfg(not(test))]
mod runtime;

/// Return the `cjson` module table (the original `luaopen_cjson`).
///
/// # Safety
///
/// `l` must be a valid Lua state pointer passed by the Lua runtime.
#[no_mangle]
pub extern "C" fn luaopen_cjson(l: *mut lua_State) -> c_int
{
    #[cfg(not(test))]
    {
        // SAFETY: Lua guarantees `l` is a valid state for the duration of the call.
        unsafe { api::open_cjson(l) }
    }
    #[cfg(test)]
    {
        let _ = l;
        0
    }
}

/// Return the `cjson.safe` module table (the original `luaopen_cjson_safe`).
///
/// # Safety
///
/// `l` must be a valid Lua state pointer passed by the Lua runtime.
#[no_mangle]
pub extern "C" fn luaopen_cjson_safe(l: *mut lua_State) -> c_int
{
    #[cfg(not(test))]
    {
        // SAFETY: Lua guarantees `l` is a valid state for the duration of the call.
        unsafe { api::open_cjson_safe(l) }
    }
    #[cfg(test)]
    {
        let _ = l;
        0
    }
}
