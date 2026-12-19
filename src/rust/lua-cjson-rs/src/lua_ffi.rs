//! Minimal hand-written Lua 5.1 / LuaJIT C API FFI declarations.
//!
//! Only the functions actually called by the ported `api/json.c` are declared.
//! LuaJIT exports both `lua_tonumber` and `lua_tolstring` as real functions
//! (the header's `lua_tostring`/`lua_pop`/etc. are macros, so their underlying
//! exported functions are declared here instead). No LuaJIT library is linked
//! from Cargo; the final executable provides these symbols.

#![allow(non_camel_case_types)]
#![cfg_attr(test, allow(dead_code))]
#![allow(improper_ctypes)]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

pub(crate) use crate::lua_State;

pub(crate) type lua_Number = f64;
pub(crate) type lua_Integer = isize;
pub(crate) type lua_CFunction = Option<unsafe extern "C" fn(*mut lua_State) -> c_int>;

pub(crate) const LUA_REGISTRYINDEX: c_int = -10000;
pub(crate) const LUA_GLOBALSINDEX: c_int = -10002;
pub(crate) const LUA_OK: c_int = 0;
pub(crate) const LUA_ERRRUN: c_int = 2;

pub(crate) const LUA_TNIL: c_int = 0;
pub(crate) const LUA_TBOOLEAN: c_int = 1;
pub(crate) const LUA_TLIGHTUSERDATA: c_int = 2;
pub(crate) const LUA_TNUMBER: c_int = 3;
pub(crate) const LUA_TSTRING: c_int = 4;
pub(crate) const LUA_TTABLE: c_int = 5;

/// `lua_upvalueindex(i)` macro from `lua.h`.
pub(crate) const fn lua_upvalueindex(i: c_int) -> c_int {
    LUA_GLOBALSINDEX - i
}

// Declarations live inside a macro so cbindgen does not copy the Lua C API
// prototypes into `lua_cjson_rs.h`; that header only declares the two module
// entry points.
macro_rules! declare_lua_ffi {
    () => {
        extern "C" {
            pub(crate) fn lua_gettop(l: *mut lua_State) -> c_int;
            pub(crate) fn lua_settop(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_pushvalue(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_insert(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_checkstack(l: *mut lua_State, sz: c_int) -> c_int;
            pub(crate) fn lua_type(l: *mut lua_State, idx: c_int) -> c_int;
            pub(crate) fn lua_typename(l: *mut lua_State, tp: c_int) -> *const c_char;
            pub(crate) fn lua_rawequal(l: *mut lua_State, idx1: c_int, idx2: c_int) -> c_int;
            pub(crate) fn lua_tonumber(l: *mut lua_State, idx: c_int) -> lua_Number;
            pub(crate) fn lua_toboolean(l: *mut lua_State, idx: c_int) -> c_int;
            pub(crate) fn lua_tolstring(
                l: *mut lua_State,
                idx: c_int,
                len: *mut usize,
            ) -> *const c_char;
            pub(crate) fn lua_objlen(l: *mut lua_State, idx: c_int) -> usize;
            pub(crate) fn lua_touserdata(l: *mut lua_State, idx: c_int) -> *mut c_void;
            pub(crate) fn lua_pushnil(l: *mut lua_State);
            pub(crate) fn lua_pushnumber(l: *mut lua_State, n: lua_Number);
            pub(crate) fn lua_pushinteger(l: *mut lua_State, n: lua_Integer);
            pub(crate) fn lua_pushlstring(l: *mut lua_State, s: *const c_char, len: usize);
            pub(crate) fn lua_pushstring(l: *mut lua_State, s: *const c_char);
            pub(crate) fn lua_pushcclosure(l: *mut lua_State, f: lua_CFunction, n: c_int);
            pub(crate) fn lua_pushboolean(l: *mut lua_State, b: c_int);
            pub(crate) fn lua_pushlightuserdata(l: *mut lua_State, p: *mut c_void);
            pub(crate) fn lua_gettable(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_getfield(l: *mut lua_State, idx: c_int, k: *const c_char);
            pub(crate) fn lua_rawget(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_rawgeti(l: *mut lua_State, idx: c_int, n: c_int);
            pub(crate) fn lua_createtable(l: *mut lua_State, narr: c_int, nrec: c_int);
            pub(crate) fn lua_newuserdata(l: *mut lua_State, sz: usize) -> *mut c_void;
            pub(crate) fn lua_getmetatable(l: *mut lua_State, objindex: c_int) -> c_int;
            pub(crate) fn lua_setfield(l: *mut lua_State, idx: c_int, k: *const c_char);
            pub(crate) fn lua_rawset(l: *mut lua_State, idx: c_int);
            pub(crate) fn lua_rawseti(l: *mut lua_State, idx: c_int, n: c_int);
            pub(crate) fn lua_setmetatable(l: *mut lua_State, objindex: c_int) -> c_int;
            pub(crate) fn lua_call(l: *mut lua_State, nargs: c_int, nresults: c_int);
            pub(crate) fn lua_pcall(
                l: *mut lua_State,
                nargs: c_int,
                nresults: c_int,
                errfunc: c_int,
            ) -> c_int;
            pub(crate) fn lua_next(l: *mut lua_State, idx: c_int) -> c_int;
            pub(crate) fn luaL_getmetafield(
                l: *mut lua_State,
                obj: c_int,
                e: *const c_char,
            ) -> c_int;
            pub(crate) fn luaL_argerror(
                l: *mut lua_State,
                numarg: c_int,
                extramsg: *const c_char,
            ) -> c_int;
            pub(crate) fn luaL_checklstring(
                l: *mut lua_State,
                numarg: c_int,
                len: *mut usize,
            ) -> *const c_char;
            pub(crate) fn luaL_checkinteger(l: *mut lua_State, numarg: c_int) -> lua_Integer;
            pub(crate) fn luaL_checkoption(
                l: *mut lua_State,
                narg: c_int,
                def: *const c_char,
                lst: *const *const c_char,
            ) -> c_int;
            pub(crate) fn luaL_checkstack(l: *mut lua_State, sz: c_int, msg: *const c_char);
            pub(crate) fn luaL_error(l: *mut lua_State, fmt: *const c_char, ...) -> c_int;
        }
    };
}
declare_lua_ffi!();

// Two distinct static marker variables whose addresses are used as
// lightuserdata keys, matching `static const char* const* json_empty_array` and
// `json_array` in the original. Distinct byte values prevent the linker from
// folding them together.
static EMPTY_ARRAY_SENTINEL: u8 = 0x5A;
static ARRAY_SENTINEL: u8 = 0xA5;

#[inline]
pub(crate) fn lightudata_mask(p: *mut c_void) -> *mut c_void {
    // Matches `#if LONG_MAX > ((1UL << 31) - 1)`:
    // LP64 Unix has 64-bit long (mask to 47 bits), Windows and 32-bit targets
    // have 32-bit long (identity).
    #[cfg(all(unix, target_pointer_width = "64"))]
    {
        ((p as usize) & ((1usize << 47) - 1)) as *mut c_void
    }
    #[cfg(not(all(unix, target_pointer_width = "64")))]
    {
        p
    }
}

#[inline]
pub(crate) fn empty_array_sentinel_key() -> *mut c_void {
    lightudata_mask(
        ptr::addr_of!(EMPTY_ARRAY_SENTINEL)
            .cast_mut()
            .cast::<c_void>(),
    )
}

#[inline]
pub(crate) fn array_sentinel_key() -> *mut c_void {
    lightudata_mask(ptr::addr_of!(ARRAY_SENTINEL).cast_mut().cast::<c_void>())
}

#[inline]
pub(crate) unsafe fn pop(l: *mut lua_State, n: c_int) {
    lua_settop(l, -n - 1);
}

/// `lua_pop(L, n)` macro from `lua.h`.
#[inline]
pub(crate) unsafe fn lua_pop(l: *mut lua_State, n: c_int) {
    lua_settop(l, -n - 1);
}

#[inline]
pub(crate) unsafe fn newtable(l: *mut lua_State) {
    lua_createtable(l, 0, 0);
}

#[inline]
pub(crate) unsafe fn is_nil(l: *mut lua_State, idx: c_int) -> bool {
    lua_type(l, idx) == LUA_TNIL
}

/// Push a static byte string that includes a trailing NUL; the NUL is excluded
/// from the Lua string length.
#[inline]
pub(crate) unsafe fn push_cstr_literal(l: *mut lua_State, bytes_with_nul: &'static [u8]) {
    lua_pushlstring(
        l,
        bytes_with_nul.as_ptr().cast::<c_char>(),
        bytes_with_nul.len() - 1,
    );
}

#[inline]
pub(crate) unsafe fn push_cfunction(
    l: *mut lua_State,
    func: unsafe extern "C" fn(*mut lua_State) -> c_int,
) {
    lua_pushcclosure(l, Some(func), 0);
}

#[inline]
pub(crate) unsafe fn argcheck(l: *mut lua_State, cond: bool, numarg: c_int, msg: &'static [u8]) {
    if !cond {
        luaL_argerror(l, numarg, msg.as_ptr().cast::<c_char>());
    }
}
