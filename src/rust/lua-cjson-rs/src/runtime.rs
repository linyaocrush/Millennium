//! Shared runtime helpers: Lua entry panic guard, config userdata lifecycle.

use core::ffi::c_int;
use core::ptr;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::lua_ffi::*;
use crate::pure::Config;

/// Run a Lua C entry point while ensuring Rust panics never unwind across the
/// C ABI. Lua errors raised via `luaL_error`/`lua_error` longjmp past this
/// frame (matching the original C behavior); actual Rust panics are caught and
/// converted into a Lua error.
pub unsafe fn guard_lua<F>(l: *mut lua_State, f: F) -> c_int
where
    F: FnOnce() -> c_int,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => {
            // No Rust-owned local with a destructor is live on the normal
            // success path here; the panic payload has already been dropped by
            // catch_unwind before this call.
            luaL_error(
                l,
                b"cjson: internal panic in Rust implementation\0"
                    .as_ptr()
                    .cast(),
            )
        }
    }
}

/// Fetch the configuration userdata stored in upvalue 1.
///
/// Our userdata payload stores a pointer to a boxed `Config`; checking both
/// levels mirrors the original null check and error string.
pub unsafe fn json_fetch_config(l: *mut lua_State) -> *mut Config {
    let cfg = fetch_config_checked(l);
    if cfg.is_null() {
        luaL_error(
            l,
            b"BUG: Unable to fetch CJSON configuration\0"
                .as_ptr()
                .cast(),
        );
    }
    cfg
}

unsafe fn fetch_config_checked(l: *mut lua_State) -> *mut Config {
    let ud = lua_touserdata(l, lua_upvalueindex(1));
    if ud.is_null() {
        return ptr::null_mut();
    }
    let slot = ud.cast::<*mut Config>();
    *slot
}

unsafe fn destroy_config_inner(l: *mut lua_State) -> c_int {
    let ud = lua_touserdata(l, 1);
    if !ud.is_null() {
        let slot = ud.cast::<*mut Config>();
        let cfg = *slot;
        if !cfg.is_null() {
            *slot = ptr::null_mut();
            drop(Box::from_raw(cfg));
        }
    }
    0
}

pub unsafe extern "C" fn json_destroy_config(l: *mut lua_State) -> c_int {
    match catch_unwind(AssertUnwindSafe(|| destroy_config_inner(l))) {
        Ok(value) => value,
        // Never raise a Lua error from a __gc finalizer; just ignore an
        // unexpected panic (the C implementation has no panic path at all).
        Err(_) => 0,
    }
}

/// Create a fresh configuration userdata on top of the Lua stack with a `__gc`
/// metatable that drops the boxed `Config`.
pub unsafe fn json_create_config(l: *mut lua_State) {
    let _ud = lua_newuserdata(l, core::mem::size_of::<*mut Config>()) as *mut *mut Config;
    // The userdata is on top of the stack; set up the metatable before
    // allocating the box so an OOM longjmp leaves a null pointer behind.
    // Locate the payload via stack index -1 after the pushes below.
    if !_ud.is_null() {
        *_ud = ptr::null_mut();
    }

    newtable(l);
    push_cfunction(l, json_destroy_config);
    lua_setfield(l, -2, b"__gc\0".as_ptr().cast());
    lua_setmetatable(l, -2);

    let cfg = Box::into_raw(Box::new(Config::new()));
    let current = lua_touserdata(l, -1) as *mut *mut Config;
    if current.is_null() {
        // Should be unreachable; free the box rather than leak it.
        drop(Box::from_raw(cfg));
        return;
    }
    *current = cfg;
}
