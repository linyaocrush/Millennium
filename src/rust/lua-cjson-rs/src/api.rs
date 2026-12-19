//! Module initialization (`lua_cjson_new`, `lua_cjson_safe_new`, `luaopen_*`).

use core::ffi::{c_char, c_int};
use core::ptr;

use crate::config::*;
use crate::decode::cb_decode;
use crate::encode::cb_encode;
use crate::lua_ffi::*;
use crate::pure::fpconv_init;
use crate::runtime::{guard_lua, json_create_config};

type LuaCFn = unsafe extern "C" fn(*mut lua_State) -> c_int;

struct RegEntry {
    name: &'static [u8],
    func: LuaCFn,
}

lua_callback!(cb_new, inner_lua_cjson_new);

static REG: [RegEntry; 14] = [
    RegEntry {
        name: b"encode\0",
        func: cb_encode,
    },
    RegEntry {
        name: b"decode\0",
        func: cb_decode,
    },
    RegEntry {
        name: b"encode_empty_table_as_object\0",
        func: cfg_encode_empty_table_as_object,
    },
    RegEntry {
        name: b"decode_array_with_array_mt\0",
        func: cfg_decode_array_with_array_mt,
    },
    RegEntry {
        name: b"encode_sparse_array\0",
        func: cfg_encode_sparse_array,
    },
    RegEntry {
        name: b"encode_max_depth\0",
        func: cfg_encode_max_depth,
    },
    RegEntry {
        name: b"decode_max_depth\0",
        func: cfg_decode_max_depth,
    },
    RegEntry {
        name: b"encode_number_precision\0",
        func: cfg_encode_number_precision,
    },
    RegEntry {
        name: b"encode_keep_buffer\0",
        func: cfg_encode_keep_buffer,
    },
    RegEntry {
        name: b"encode_invalid_numbers\0",
        func: cfg_encode_invalid_numbers,
    },
    RegEntry {
        name: b"decode_invalid_numbers\0",
        func: cfg_decode_invalid_numbers,
    },
    RegEntry {
        name: b"encode_escape_forward_slash\0",
        func: cfg_encode_escape_forward_slash,
    },
    RegEntry {
        name: b"encode_skip_unsupported_value_types\0",
        func: cfg_encode_skip_unsupported_value_types,
    },
    RegEntry {
        name: b"new\0",
        func: cb_new,
    },
];

/// Lua 5.1 compatibility version of `luaL_setfuncs` (borrowed from Lua 5.2).
#[allow(non_snake_case)]
unsafe fn compat_luaL_setfuncs(l: *mut lua_State, reg: &[RegEntry], nup: c_int) {
    luaL_checkstack(l, nup, b"too many upvalues\0".as_ptr().cast::<c_char>());
    for entry in reg {
        for _ in 0..nup {
            lua_pushvalue(l, -nup);
        }
        lua_pushcclosure(l, Some(entry.func), nup);
        lua_setfield(l, -(nup + 2), entry.name.as_ptr().cast::<c_char>());
    }
    pop(l, nup);
}

unsafe fn inner_lua_cjson_new(l: *mut lua_State) -> c_int {
    fpconv_init();

    let empty_key = empty_array_sentinel_key();
    let array_key = array_sentinel_key();

    lua_pushlightuserdata(l, empty_key);
    lua_rawget(l, LUA_REGISTRYINDEX);
    if is_nil(l, -1) {
        pop(l, 1);

        lua_pushlightuserdata(l, empty_key);
        newtable(l);
        lua_rawset(l, LUA_REGISTRYINDEX);

        lua_pushlightuserdata(l, array_key);
        newtable(l);
        lua_rawset(l, LUA_REGISTRYINDEX);
    }

    newtable(l);
    json_create_config(l);
    compat_luaL_setfuncs(l, &REG, 1);

    lua_pushlightuserdata(l, ptr::null_mut());
    lua_setfield(l, -2, b"null\0".as_ptr().cast::<c_char>());

    lua_pushlightuserdata(l, empty_key);
    lua_rawget(l, LUA_REGISTRYINDEX);
    lua_setfield(l, -2, b"empty_array_mt\0".as_ptr().cast::<c_char>());

    lua_pushlightuserdata(l, array_key);
    lua_rawget(l, LUA_REGISTRYINDEX);
    lua_setfield(l, -2, b"array_mt\0".as_ptr().cast::<c_char>());

    lua_pushlightuserdata(l, array_key);
    lua_setfield(l, -2, b"empty_array\0".as_ptr().cast::<c_char>());

    push_cstr_literal(l, b"cjson\0");
    lua_setfield(l, -2, b"_NAME\0".as_ptr().cast::<c_char>());

    push_cstr_literal(l, b"2.1.0.11\0");
    lua_setfield(l, -2, b"_VERSION\0".as_ptr().cast::<c_char>());

    1
}

unsafe fn inner_protect_conversion(l: *mut lua_State) -> c_int {
    argcheck(l, lua_gettop(l) == 1, 1, b"expected 1 argument\0");

    lua_pushvalue(l, lua_upvalueindex(1));
    lua_insert(l, 1);
    let err = lua_pcall(l, 1, 1, 0);
    if err == LUA_OK {
        return 1;
    }
    if err == LUA_ERRRUN {
        lua_pushnil(l);
        lua_insert(l, -2);
        return 2;
    }
    luaL_error(
        l,
        b"Memory allocation error in CJSON protected call\0"
            .as_ptr()
            .cast::<c_char>(),
    )
}
lua_callback!(cb_protected, inner_protect_conversion);

unsafe fn inner_lua_cjson_safe_new(l: *mut lua_State) -> c_int {
    inner_lua_cjson_new(l);

    push_cfunction(l, cb_safe_new);
    lua_setfield(l, -2, b"new\0".as_ptr().cast::<c_char>());

    for name in [b"decode\0".as_slice(), b"encode\0".as_slice()] {
        lua_getfield(l, -1, name.as_ptr().cast::<c_char>());
        lua_pushcclosure(l, Some(cb_protected), 1);
        lua_setfield(l, -2, name.as_ptr().cast::<c_char>());
    }

    1
}
lua_callback!(cb_safe_new, inner_lua_cjson_safe_new);

pub unsafe fn open_cjson(l: *mut lua_State) -> c_int {
    guard_lua(l, || unsafe {
        inner_lua_cjson_new(l);
        1
    })
}

pub unsafe fn open_cjson_safe(l: *mut lua_State) -> c_int {
    guard_lua(l, || unsafe {
        inner_lua_cjson_safe_new(l);
        1
    })
}
