//! JSON encoder (`json_encode` / `json_append_data` port).

use core::ffi::{c_char, c_int};
use core::ptr;

use crate::lua_ffi::*;
use crate::pure::{
    append_json_string, c_double_to_int, escape_forward_slash, fpconv_format, is_excessively_sparse, Config,
};
use crate::runtime::json_fetch_config;

#[derive(Copy, Clone)]
enum EncodeErrorKind
{
    CannotSerialise
    {
        type_name: *const c_char,
        reason: &'static [u8],
    },
    ExcessiveNesting(c_int),
}

#[derive(Copy, Clone)]
struct EncodeError
{
    kind: EncodeErrorKind,
}

#[derive(Copy, Clone)]
enum AppendResult
{
    Normal,
    Skipped,
}

unsafe fn cannot_serialise(l: *mut lua_State, lindex: c_int, reason: &'static [u8]) -> EncodeError
{
    let type_name = lua_typename(l, lua_type(l, lindex));
    EncodeError { kind: EncodeErrorKind::CannotSerialise { type_name, reason } }
}

unsafe fn raise_encode_error(l: *mut lua_State, err: EncodeError) -> c_int
{
    match err.kind
    {
        EncodeErrorKind::CannotSerialise { type_name, reason } =>
        {
            luaL_error(l, b"Cannot serialise %s: %s\0".as_ptr().cast::<c_char>(), type_name, reason.as_ptr().cast::<c_char>())
        }
        EncodeErrorKind::ExcessiveNesting(depth) =>
        {
            luaL_error(l, b"Cannot serialise, excessive nesting (%d)\0".as_ptr().cast::<c_char>(), depth)
        }
    }
}

unsafe fn json_append_string(l: *mut lua_State, json: *mut Vec<u8>, lindex: c_int)
{
    let mut len: usize = 0;
    let s = lua_tolstring(l, lindex, &mut len);
    let bytes: &[u8] = if s.is_null() { &[] } else { core::slice::from_raw_parts(s.cast::<u8>(), len) };
    append_json_string(&mut *json, bytes, escape_forward_slash());
}

unsafe fn json_append_number(l: *mut lua_State, cfg: *mut Config, json: *mut Vec<u8>, lindex: c_int) -> Result<(), EncodeError>
{
    // LUA_VERSION_NUM is 501 in LuaJIT, so the `#if LUA_VERSION_NUM >= 503`
    // integer path in json.c is not compiled; every Lua number goes through
    // lua_tonumber -> fpconv_g_fmt.
    let num = lua_tonumber(l, lindex);
    let invalid = (*cfg).encode_invalid_numbers;

    if invalid == 0
    {
        if num.is_infinite() || num.is_nan()
        {
            return Err(cannot_serialise(l, lindex, b"must not be NaN or Infinity\0"));
        }
    }
    else if invalid == 1
    {
        if num.is_nan()
        {
            (*json).extend_from_slice(b"NaN");
            return Ok(());
        }
        if num.is_infinite()
        {
            if num < 0.0
            {
                (*json).extend_from_slice(b"-Infinity");
            }
            else
            {
                (*json).extend_from_slice(b"Infinity");
            }
            return Ok(());
        }
    }
    else
    {
        if num.is_infinite() || num.is_nan()
        {
            (*json).extend_from_slice(b"null");
            return Ok(());
        }
    }

    let mut tmp = [0u8; 32];
    let precision = (*cfg).encode_number_precision;
    let len = fpconv_format(&mut tmp, num, precision);
    if len > 0
    {
        let count = core::cmp::min(len as usize, tmp.len());
        (*json).extend_from_slice(&tmp[..count]);
    }
    Ok(())
}

unsafe fn json_check_encode_depth(l: *mut lua_State, cfg: *mut Config, current_depth: c_int) -> Result<(), EncodeError>
{
    if current_depth <= (*cfg).encode_max_depth && lua_checkstack(l, 3) != 0
    {
        return Ok(());
    }
    Err(EncodeError { kind: EncodeErrorKind::ExcessiveNesting(current_depth) })
}

#[derive(Copy, Clone)]
enum EncodeFrame
{
    Array
    {
        depth: c_int,
        length: c_int,
        raw: c_int,
        next_i: c_int,
        comma: c_int,
        json_pos: usize,
    },
    Object
    {
        depth: c_int,
        comma: c_int,
        json_pos: usize,
    },
}

unsafe fn lua_array_length(l: *mut lua_State, cfg: *mut Config) -> Result<c_int, EncodeError>
{
    let mut max: c_int = 0;
    let mut items: c_int = 0;

    lua_pushnil(l);
    while lua_next(l, -2) != 0
    {
        if lua_type(l, -2) == LUA_TNUMBER
        {
            let k = lua_tonumber(l, -2);
            if k != 0.0
            {
                if k.floor() == k && k >= 1.0
                {
                    if k > max as f64
                    {
                        max = c_double_to_int(k);
                    }
                    items = items.wrapping_add(1);
                    lua_pop(l, 1);
                    continue;
                }
            }
        }

        lua_pop(l, 2);
        return Ok(-1);
    }

    let ratio = (*cfg).encode_sparse_ratio;
    let safe = (*cfg).encode_sparse_safe;
    if is_excessively_sparse(max, items, ratio, safe)
    {
        if (*cfg).encode_sparse_convert == 0
        {
            return Err(cannot_serialise(l, -1, b"excessively sparse array\0"));
        }
        return Ok(-1);
    }

    Ok(max)
}

/// Iterative equivalent of the original recursive `json_append_data` /
/// `json_append_array` / `json_append_object`. Active containers live on a
/// heap frame stack so unoptimized debug builds keep constant native stack
/// usage at any configured nesting depth, while Lua stack operations and
/// traversal order remain identical to the C implementation.
unsafe fn json_append_data(
    l: *mut lua_State,
    cfg: *mut Config,
    current_depth: c_int,
    json: *mut Vec<u8>,
) -> Result<AppendResult, EncodeError>
{
    let mut frames: Vec<EncodeFrame> = Vec::new();
    // 0 = encode value at top of Lua stack, 1 = fetch next element/entry,
    // 2 = attach completed value to its parent frame.
    let mut mode: u8 = 0;
    let mut value_depth = current_depth;
    let mut finish_result = AppendResult::Normal;

    loop
    {
        if mode == 0
        {
            match lua_type(l, -1)
            {
                LUA_TSTRING =>
                {
                    json_append_string(l, json, -1);
                    finish_result = AppendResult::Normal;
                    mode = 2;
                }
                LUA_TNUMBER =>
                {
                    json_append_number(l, cfg, json, -1)?;
                    finish_result = AppendResult::Normal;
                    mode = 2;
                }
                LUA_TBOOLEAN =>
                {
                    if lua_toboolean(l, -1) != 0
                    {
                        (*json).extend_from_slice(b"true");
                    }
                    else
                    {
                        (*json).extend_from_slice(b"false");
                    }
                    finish_result = AppendResult::Normal;
                    mode = 2;
                }
                LUA_TNIL =>
                {
                    (*json).extend_from_slice(b"null");
                    finish_result = AppendResult::Normal;
                    mode = 2;
                }
                LUA_TLIGHTUSERDATA =>
                {
                    let p = lua_touserdata(l, -1);
                    if p.is_null()
                    {
                        (*json).extend_from_slice(b"null");
                    }
                    else if p == array_sentinel_key()
                    {
                        // Original calls json_append_array(..., 0, 1).
                        (*json).extend_from_slice(b"[]");
                    }
                    // Other lightuserdata values emit nothing, matching the C switch.
                    finish_result = AppendResult::Normal;
                    mode = 2;
                }
                LUA_TTABLE =>
                {
                    let depth = value_depth.wrapping_add(1);
                    json_check_encode_depth(l, cfg, depth)?;

                    let mut as_array: c_int = 0;
                    let mut raw: c_int = 1;
                    let mut len: c_int = 0;

                    let has_metatable = lua_getmetatable(l, -1);
                    if has_metatable != 0
                    {
                        lua_pushlightuserdata(l, array_sentinel_key());
                        lua_rawget(l, LUA_REGISTRYINDEX);
                        as_array = lua_rawequal(l, -1, -2);
                        if as_array != 0
                        {
                            raw = 1;
                            lua_pop(l, 2);
                            len = lua_objlen(l, -1) as c_int;
                        }
                        else
                        {
                            raw = 0;
                            lua_pop(l, 2);
                            if luaL_getmetafield(l, -1, b"__len\0".as_ptr().cast()) != 0
                            {
                                lua_pushvalue(l, -2);
                                lua_call(l, 1, 1);
                                len = c_double_to_int(lua_tonumber(l, -1));
                                lua_pop(l, 1);
                                as_array = 1;
                            }
                        }
                    }

                    let mut use_array = false;
                    if as_array != 0
                    {
                        use_array = true;
                    }
                    else
                    {
                        len = lua_array_length(l, cfg)?;

                        if len > 0 || (len == 0 && (*cfg).encode_empty_table_as_object == 0)
                        {
                            use_array = true;
                        }
                        else
                        {
                            if has_metatable != 0
                            {
                                lua_getmetatable(l, -1);
                                lua_pushlightuserdata(l, empty_array_sentinel_key());
                                lua_rawget(l, LUA_REGISTRYINDEX);
                                as_array = lua_rawequal(l, -1, -2);
                                lua_pop(l, 2);
                                if as_array != 0
                                {
                                    len = lua_objlen(l, -1) as c_int;
                                    raw = 1;
                                    use_array = true;
                                }
                            }
                        }
                    }

                    if use_array
                    {
                        (*json).push(b'[');
                        if len <= 0
                        {
                            (*json).push(b']');
                            finish_result = AppendResult::Normal;
                            mode = 2;
                        }
                        else
                        {
                            frames.push(EncodeFrame::Array { depth, length: len, raw, next_i: 1, comma: 0, json_pos: 0 });
                            mode = 1;
                        }
                    }
                    else
                    {
                        (*json).push(b'{');
                        lua_pushnil(l);
                        frames.push(EncodeFrame::Object { depth, comma: 0, json_pos: 0 });
                        mode = 1;
                    }
                }
                _ =>
                {
                    if (*cfg).encode_skip_unsupported_value_types != 0
                    {
                        finish_result = AppendResult::Skipped;
                        mode = 2;
                    }
                    else
                    {
                        return Err(cannot_serialise(l, -1, b"type not supported\0"));
                    }
                }
            }
        }
        else if mode == 1
        {
            let idx = frames.len() - 1;
            let frame = frames[idx];
            match frame
            {
                EncodeFrame::Array { depth, length, raw, next_i, comma, json_pos: _ } =>
                {
                    if next_i > length
                    {
                        (*json).push(b']');
                        frames.pop();
                        finish_result = AppendResult::Normal;
                        mode = 2;
                    }
                    else
                    {
                        let pos = (*json).len();
                        let new_comma = comma.wrapping_add(1);
                        let new_next = next_i.wrapping_add(1);
                        frames[idx] = EncodeFrame::Array
                        {
                            depth,
                            length,
                            raw,
                            next_i: new_next,
                            comma: new_comma,
                            json_pos: pos,
                        };
                        if comma > 0
                        {
                            (*json).push(b',');
                        }
                        if raw != 0
                        {
                            lua_rawgeti(l, -1, next_i);
                        }
                        else
                        {
                            lua_pushinteger(l, next_i as lua_Integer);
                            lua_gettable(l, -2);
                        }
                        value_depth = depth;
                        mode = 0;
                    }
                }
                EncodeFrame::Object { depth, comma, json_pos: _ } =>
                {
                    if lua_next(l, -2) != 0
                    {
                        let pos = (*json).len();
                        let new_comma = comma.wrapping_add(1);
                        frames[idx] = EncodeFrame::Object { depth, comma: new_comma, json_pos: pos };
                        if comma > 0
                        {
                            (*json).push(b',');
                        }

                        let keytype = lua_type(l, -2);
                        if keytype == LUA_TNUMBER
                        {
                            (*json).push(b'"');
                            json_append_number(l, cfg, json, -2)?;
                            (*json).extend_from_slice(b"\":");
                        }
                        else if keytype == LUA_TSTRING
                        {
                            json_append_string(l, json, -2);
                            (*json).push(b':');
                        }
                        else
                        {
                            return Err(cannot_serialise(l, -2, b"table key must be a number or string\0"));
                        }

                        value_depth = depth;
                        mode = 0;
                    }
                    else
                    {
                        (*json).push(b'}');
                        frames.pop();
                        finish_result = AppendResult::Normal;
                        mode = 2;
                    }
                }
            }
        }
        else
        {
            if frames.is_empty()
            {
                return Ok(finish_result);
            }

            let idx = frames.len() - 1;
            let frame = frames[idx];
            match frame
            {
                EncodeFrame::Array { depth, length, raw, next_i, comma, json_pos } =>
                {
                    let mut new_comma = comma;
                    if matches!(finish_result, AppendResult::Skipped)
                    {
                        (*json).truncate(json_pos);
                        if new_comma == 1
                        {
                            new_comma = 0;
                        }
                    }
                    frames[idx] = EncodeFrame::Array { depth, length, raw, next_i, comma: new_comma, json_pos };
                }
                EncodeFrame::Object { depth, comma, json_pos } =>
                {
                    let mut new_comma = comma;
                    if matches!(finish_result, AppendResult::Skipped)
                    {
                        (*json).truncate(json_pos);
                        if new_comma == 1
                        {
                            new_comma = 0;
                        }
                    }
                    frames[idx] = EncodeFrame::Object { depth, comma: new_comma, json_pos };
                }
            }

            lua_pop(l, 1);
            mode = 1;
        }
    }
}

unsafe fn inner_json_encode(l: *mut lua_State) -> c_int
{
    let cfg = json_fetch_config(l);
    argcheck(l, lua_gettop(l) == 1, 1, b"expected 1 argument\0");

    let keep = (*cfg).encode_keep_buffer != 0;
    let mut local_buf: Option<Vec<u8>> = if keep { None } else { Some(Vec::with_capacity(1023)) };
    let buf_ptr: *mut Vec<u8> = if keep
    {
        let p = ptr::addr_of_mut!((*cfg).encode_buf);
        (*p).clear();
        p
    }
    else
    {
        local_buf.as_mut().map_or(ptr::null_mut(), |buf| buf as *mut Vec<u8>)
    };

    if let Err(err) = json_append_data(l, cfg, 0, buf_ptr)
    {
        // Drop the temporary buffer before longjmping out via luaL_error.
        drop(local_buf);
        return raise_encode_error(l, err);
    }

    let (data_ptr, data_len) =
    {
        let buf = &*buf_ptr;
        (buf.as_ptr(), buf.len())
    };
    lua_pushlstring(l, data_ptr.cast::<c_char>(), data_len);
    1
}
lua_callback!(cb_encode, inner_json_encode);
