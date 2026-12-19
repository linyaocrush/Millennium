//! Lua C functions implementing the configuration API.

use core::ffi::{c_char, c_int};
use core::ptr;

use crate::lua_ffi::*;
use crate::pure::{c_format_two_ints, set_escape_forward_slash, Config};
use crate::runtime::json_fetch_config;

const INT_MAX: c_int = i32::MAX;

/// Ensure the correct number of arguments are present, padding missing ones
/// with nil, then return the configuration pointer.
unsafe fn json_arg_init(l: *mut lua_State, args: c_int) -> *mut Config {
    argcheck(
        l,
        lua_gettop(l) <= args,
        args + 1,
        b"found too many arguments\0",
    );
    while lua_gettop(l) < args {
        lua_pushnil(l);
    }
    json_fetch_config(l)
}

unsafe fn json_integer_option(
    l: *mut lua_State,
    optindex: c_int,
    setting: *mut c_int,
    min: c_int,
    max: c_int,
) -> c_int {
    if !is_nil(l, optindex) {
        // The C implementation stores `luaL_checkinteger` into an `int`, so
        // truncate before the range check to preserve that behavior.
        let value: c_int = luaL_checkinteger(l, optindex) as c_int;
        let mut errmsg = [0u8; 64];
        let _ = c_format_two_ints(
            errmsg.as_mut_ptr().cast::<c_char>(),
            errmsg.len(),
            b"expected integer between %d and %d\0"
                .as_ptr()
                .cast::<c_char>(),
            min,
            max,
        );
        if !(min <= value && value <= max) {
            luaL_argerror(l, 1, errmsg.as_ptr().cast::<c_char>());
        }
        *setting = value;
    }

    lua_pushinteger(l, *setting as lua_Integer);
    1
}

unsafe fn json_enum_option(
    l: *mut lua_State,
    optindex: c_int,
    setting: *mut c_int,
    options: Option<&[*const c_char]>,
    bool_true_in: c_int,
) -> c_int {
    let bool_options: [*const c_char; 3] = [
        b"off\0".as_ptr().cast::<c_char>(),
        b"on\0".as_ptr().cast::<c_char>(),
        ptr::null(),
    ];
    let mut bool_true = bool_true_in;
    let opts_ptr: *const *const c_char = match options {
        Some(arr) => arr.as_ptr(),
        None => {
            bool_true = 1;
            bool_options.as_ptr()
        }
    };

    if !is_nil(l, optindex) {
        if bool_true != 0 && lua_type(l, optindex) == LUA_TBOOLEAN {
            *setting = lua_toboolean(l, optindex) * bool_true;
        } else {
            *setting = luaL_checkoption(l, optindex, ptr::null(), opts_ptr);
        }
    }

    let setting_value = *setting;
    if bool_true != 0 && (setting_value == 0 || setting_value == bool_true) {
        lua_pushboolean(l, setting_value);
    } else {
        let string_ptr = match options {
            Some(arr) => arr[setting_value as usize],
            None => bool_options[setting_value as usize],
        };
        lua_pushstring(l, string_ptr);
    }
    1
}

unsafe fn inner_encode_sparse_array(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 3);
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_sparse_convert),
        None,
        1,
    );
    json_integer_option(
        l,
        2,
        ptr::addr_of_mut!((*cfg).encode_sparse_ratio),
        0,
        INT_MAX,
    );
    json_integer_option(
        l,
        3,
        ptr::addr_of_mut!((*cfg).encode_sparse_safe),
        0,
        INT_MAX,
    );
    3
}
lua_callback!(cfg_encode_sparse_array, inner_encode_sparse_array);

unsafe fn inner_encode_max_depth(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_integer_option(l, 1, ptr::addr_of_mut!((*cfg).encode_max_depth), 1, INT_MAX)
}
lua_callback!(cfg_encode_max_depth, inner_encode_max_depth);

unsafe fn inner_decode_max_depth(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_integer_option(l, 1, ptr::addr_of_mut!((*cfg).decode_max_depth), 1, INT_MAX)
}
lua_callback!(cfg_decode_max_depth, inner_decode_max_depth);

unsafe fn inner_encode_number_precision(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_integer_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_number_precision),
        1,
        16,
    )
}
lua_callback!(cfg_encode_number_precision, inner_encode_number_precision);

unsafe fn inner_encode_empty_table_as_object(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_empty_table_as_object),
        None,
        1,
    )
}
lua_callback!(
    cfg_encode_empty_table_as_object,
    inner_encode_empty_table_as_object
);

unsafe fn inner_decode_array_with_array_mt(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).decode_array_with_array_mt),
        None,
        1,
    );
    1
}
lua_callback!(
    cfg_decode_array_with_array_mt,
    inner_decode_array_with_array_mt
);

unsafe fn inner_encode_skip_unsupported_value_types(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_skip_unsupported_value_types),
        None,
        1,
    );
    1
}
lua_callback!(
    cfg_encode_skip_unsupported_value_types,
    inner_encode_skip_unsupported_value_types
);

unsafe fn inner_encode_keep_buffer(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    let old_value = (*cfg).encode_keep_buffer;
    let ret = json_enum_option(l, 1, ptr::addr_of_mut!((*cfg).encode_keep_buffer), None, 1);

    if (old_value ^ (*cfg).encode_keep_buffer) != 0 {
        if (*cfg).encode_keep_buffer != 0 {
            (*cfg).encode_buf = Vec::with_capacity(1023);
        } else {
            (*cfg).encode_buf = Vec::new();
        }
    }
    ret
}
lua_callback!(cfg_encode_keep_buffer, inner_encode_keep_buffer);

unsafe fn inner_encode_invalid_numbers(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    let options: [*const c_char; 4] = [
        b"off\0".as_ptr().cast::<c_char>(),
        b"on\0".as_ptr().cast::<c_char>(),
        b"null\0".as_ptr().cast::<c_char>(),
        ptr::null(),
    ];
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_invalid_numbers),
        Some(&options),
        1,
    );
    1
}
lua_callback!(cfg_encode_invalid_numbers, inner_encode_invalid_numbers);

unsafe fn inner_decode_invalid_numbers(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).decode_invalid_numbers),
        None,
        1,
    );
    1
}
lua_callback!(cfg_decode_invalid_numbers, inner_decode_invalid_numbers);

unsafe fn inner_encode_escape_forward_slash(l: *mut lua_State) -> c_int {
    let cfg = json_arg_init(l, 1);
    let ret = json_enum_option(
        l,
        1,
        ptr::addr_of_mut!((*cfg).encode_escape_forward_slash),
        None,
        1,
    );
    set_escape_forward_slash((*cfg).encode_escape_forward_slash != 0);
    ret
}
lua_callback!(
    cfg_encode_escape_forward_slash,
    inner_encode_escape_forward_slash
);
