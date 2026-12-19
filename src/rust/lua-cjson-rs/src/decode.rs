//! JSON decoder (`json_decode` / tokenizer / parser port).

use core::ffi::{c_char, c_int, c_longlong};
use core::ptr;

use crate::lua_ffi::*;
use crate::pure::{
    codepoint_to_utf8, escape2char, hexdigit2int, locale_decimal_point, token_for_byte, valid_number_character, Config, TokenType, TOKEN_NAMES,
};
use crate::runtime::json_fetch_config;

macro_rules! declare_decode_crt_ffi {
    () => {
        extern "C" {
            fn strtod(nptr: *const c_char, endptr: *mut *mut c_char) -> f64;
            fn strtoll(nptr: *const c_char, endptr: *mut *mut c_char, base: c_int) -> c_longlong;
        }
    };
}
declare_decode_crt_ffi!();

const ERROR_INVALID_TOKEN: &[u8] = b"invalid token\0";
const ERROR_UNEXPECTED_END: &[u8] = b"unexpected end of string\0";
const ERROR_INVALID_ESCAPE: &[u8] = b"invalid escape code\0";
const ERROR_INVALID_UNICODE: &[u8] = b"invalid unicode escape code\0";
const ERROR_INVALID_NUMBER: &[u8] = b"invalid number\0";

#[derive(Copy, Clone)]
struct Token
{
    ttype: TokenType,
    index: usize,
    string_len: usize,
    error: &'static [u8],
    number: f64,
    integer: lua_Integer,
    boolean: c_int,
}

impl Token
{
    fn simple(ttype: TokenType, index: usize) -> Self
    {
        Self { ttype, index, string_len: 0, error: b"", number: 0.0, integer: 0, boolean: 0 }
    }

    fn error(err: &'static [u8], index: usize) -> Self
    {
        Self { ttype: TokenType::Error, index, string_len: 0, error: err, number: 0.0, integer: 0, boolean: 0 }
    }

    fn boolean(value: bool, index: usize) -> Self
    {
        Self { ttype: TokenType::Boolean, index, string_len: 0, error: b"", number: 0.0, integer: 0, boolean: if value { 1 } else { 0 } }
    }
}

#[derive(Copy, Clone)]
enum DecodeError
{
    Parse
    {
        expected: &'static [u8],
        found: &'static [u8],
        position: c_int,
    },
    Nested
    {
        depth: c_int,
        position: c_int,
    },
}

fn parse_error(token: &Token, expected: &'static [u8]) -> DecodeError
{
    let found = if token.ttype == TokenType::Error { token.error } else { TOKEN_NAMES[token.ttype as usize] };
    DecodeError::Parse { expected, found, position: token.index.wrapping_add(1) as c_int }
}

unsafe fn raise_decode_error(l: *mut lua_State, err: DecodeError) -> c_int
{
    match err
    {
        DecodeError::Parse { expected, found, position } =>
        {
            luaL_error(
                l,
                b"Expected %s but found %s at character %d\0".as_ptr().cast::<c_char>(),
                expected.as_ptr().cast::<c_char>(),
                found.as_ptr().cast::<c_char>(),
                position,
            )
        }
        DecodeError::Nested { depth, position } =>
        {
            luaL_error(
                l,
                b"Found too many nested data structures (%d) at character %d\0".as_ptr().cast::<c_char>(),
                depth,
                position,
            )
        }
    }
}

struct ParseState
{
    data: *const u8,
    len: usize,
    pos: usize,
    tmp: *mut Vec<u8>,
    cfg: *mut Config,
    current_depth: c_int,
}

impl ParseState
{
    #[inline]
    fn byte_at(&self, idx: usize) -> u8
    {
        if idx < self.len
        {
            unsafe { *self.data.add(idx) }
        }
        else
        {
            0
        }
    }

    #[inline]
    fn starts_with(&self, at: usize, expected: &[u8]) -> bool
    {
        let mut i = 0usize;
        while i < expected.len()
        {
            if self.byte_at(at.wrapping_add(i)) != expected[i]
            {
                return false;
            }
            i += 1;
        }
        true
    }

    #[inline]
    fn starts_with_ci(&self, at: usize, expected: &[u8]) -> bool
    {
        let mut i = 0usize;
        while i < expected.len()
        {
            let got = self.byte_at(at.wrapping_add(i)).to_ascii_lowercase();
            if got != expected[i]
            {
                return false;
            }
            i += 1;
        }
        true
    }

    fn is_invalid_number(&self) -> bool
    {
        let mut p = self.pos;
        if self.byte_at(p) == b'+'
        {
            return true;
        }
        if self.byte_at(p) == b'-'
        {
            p = p.wrapping_add(1);
        }
        let c = self.byte_at(p);
        if c == b'0'
        {
            let ch2 = self.byte_at(p.wrapping_add(1));
            if (ch2 | 0x20) == b'x' || (b'0'..=b'9').contains(&ch2)
            {
                return true;
            }
            return false;
        }
        else if c <= b'9'
        {
            return false;
        }
        if self.starts_with_ci(p, b"inf")
        {
            return true;
        }
        if self.starts_with_ci(p, b"nan")
        {
            return true;
        }
        false
    }

    fn decode_hex4(&self, offset: usize) -> i32
    {
        let mut digit = [0i32; 4];
        let mut i = 0usize;
        while i < 4
        {
            let d = hexdigit2int(self.byte_at(offset.wrapping_add(i)));
            if d < 0
            {
                return -1;
            }
            digit[i] = d;
            i += 1;
        }
        (digit[0] << 12) + (digit[1] << 8) + (digit[2] << 4) + digit[3]
    }

    unsafe fn append_unicode_escape(&mut self) -> bool
    {
        let ptr_pos = self.pos;
        let mut codepoint = self.decode_hex4(ptr_pos.wrapping_add(2));
        if codepoint < 0
        {
            return false;
        }

        let mut escape_len = 6usize;
        if (codepoint & 0xF800) == 0xD800
        {
            if (codepoint & 0x400) != 0
            {
                return false;
            }
            if self.byte_at(ptr_pos.wrapping_add(escape_len)) != b'\\'
                || self.byte_at(ptr_pos.wrapping_add(escape_len).wrapping_add(1)) != b'u'
            {
                return false;
            }
            let surrogate_low = self.decode_hex4(ptr_pos.wrapping_add(2 + escape_len));
            if surrogate_low < 0
            {
                return false;
            }
            if (surrogate_low & 0xFC00) != 0xDC00
            {
                return false;
            }
            codepoint = ((codepoint & 0x3FF) << 10) | (surrogate_low & 0x3FF);
            codepoint += 0x10000;
            escape_len = 12;
        }

        let mut utf8 = [0u8; 4];
        let len = codepoint_to_utf8(&mut utf8, codepoint);
        if len == 0
        {
            return false;
        }
        (*self.tmp).extend_from_slice(&utf8[..len]);
        self.pos = ptr_pos.wrapping_add(escape_len);
        true
    }
}

fn fpconv_strtod_at(data: *const u8, len: usize, pos: usize) -> (f64, usize)
{
    let locale = locale_decimal_point();
    let start_ptr = unsafe { data.add(pos) } as *const c_char;
    if locale == b'.'
    {
        let mut endptr: *mut c_char = ptr::null_mut();
        let value = unsafe { strtod(start_ptr, &mut endptr) };
        let off = unsafe { endptr.offset_from(start_ptr) };
        let consumed = if off > 0 { off as usize } else { 0 };
        return (value, pos.wrapping_add(consumed));
    }

    let byte_at = |idx: usize| -> u8
    {
        if idx < len
        {
            unsafe { *data.add(idx) }
        }
        else
        {
            0
        }
    };

    let mut buflen = 0usize;
    loop
    {
        let b = byte_at(pos.wrapping_add(buflen));
        if b == 0 || !valid_number_character(b)
        {
            break;
        }
        buflen += 1;
    }
    if buflen == 0
    {
        return (0.0, pos);
    }

    let mut buf: Vec<u8> = Vec::with_capacity(buflen.saturating_add(1));
    let mut replaced = false;
    for i in 0..buflen
    {
        let mut b = byte_at(pos.wrapping_add(i));
        if b == b'.' && !replaced
        {
            b = locale;
            replaced = true;
        }
        buf.push(b);
    }
    buf.push(0);

    let mut endptr: *mut c_char = ptr::null_mut();
    let value = unsafe { strtod(buf.as_ptr().cast::<c_char>(), &mut endptr) };
    let off = unsafe { endptr.offset_from(buf.as_ptr().cast::<c_char>()) };
    let consumed = if off > 0 { off as usize } else { 0 };
    (value, pos.wrapping_add(consumed))
}

fn next_string_token(st: &mut ParseState, index: usize) -> Token
{
    st.pos = index.wrapping_add(1);
    unsafe {
        (*st.tmp).clear();
    }

    loop
    {
        let ch = st.byte_at(st.pos);
        if ch == b'"'
        {
            break;
        }
        if ch == 0
        {
            return Token::error(ERROR_UNEXPECTED_END, st.pos);
        }

        let mut out = ch;
        if ch == b'\\'
        {
            let esc = st.byte_at(st.pos.wrapping_add(1));
            let translated = escape2char(esc);
            if translated == b'u'
            {
                if unsafe { st.append_unicode_escape() }
                {
                    continue;
                }
                return Token::error(ERROR_INVALID_UNICODE, st.pos);
            }
            if translated == 0
            {
                return Token::error(ERROR_INVALID_ESCAPE, st.pos);
            }
            out = translated;
            st.pos = st.pos.wrapping_add(1);
        }
        unsafe {
            (*st.tmp).push(out);
        }
        st.pos = st.pos.wrapping_add(1);
    }

    st.pos = st.pos.wrapping_add(1);
    let mut token = Token::simple(TokenType::String, index);
    token.string_len = unsafe { (*st.tmp).len() };
    token
}

fn next_number_token(st: &mut ParseState, index: usize) -> Token
{
    let start = st.pos;
    let start_ptr = unsafe { st.data.add(start) } as *const c_char;
    let mut endptr: *mut c_char = ptr::null_mut();
    let integer = unsafe { strtoll(start_ptr, &mut endptr, 10) };
    let consumed_isize = unsafe { endptr.offset_from(start_ptr) };
    let consumed = if consumed_isize > 0 { consumed_isize as usize } else { 0 };
    let next_byte = st.byte_at(start.wrapping_add(consumed));

    if consumed == 0 || next_byte == b'.' || next_byte == b'e' || next_byte == b'E' || next_byte == b'x'
    {
        let (number, newpos) = fpconv_strtod_at(st.data, st.len, start);
        if newpos == start
        {
            return Token::error(ERROR_INVALID_NUMBER, start);
        }
        st.pos = newpos;
        let mut token = Token::simple(TokenType::Number, index);
        token.number = number;
        token
    }
    else
    {
        st.pos = start.wrapping_add(consumed);
        let mut token = Token::simple(TokenType::Integer, index);
        token.integer = integer as lua_Integer;
        token
    }
}

fn next_token(st: &mut ParseState) -> Token
{
    let mut ch: u8;
    let mut ttype: TokenType;
    loop
    {
        ch = st.byte_at(st.pos);
        ttype = token_for_byte(ch);
        if ttype != TokenType::Whitespace
        {
            break;
        }
        st.pos = st.pos.wrapping_add(1);
    }

    let index = st.pos;
    if ttype == TokenType::Error
    {
        return Token::error(ERROR_INVALID_TOKEN, index);
    }
    if ttype == TokenType::End
    {
        return Token::simple(TokenType::End, index);
    }
    if ttype != TokenType::Unknown
    {
        st.pos = st.pos.wrapping_add(1);
        return Token::simple(ttype, index);
    }

    let decode_invalid = unsafe { (*st.cfg).decode_invalid_numbers != 0 };
    if ch == b'"'
    {
        return next_string_token(st, index);
    }
    else if ch == b'-' || ch.is_ascii_digit()
    {
        if !decode_invalid && st.is_invalid_number()
        {
            return Token::error(ERROR_INVALID_NUMBER, index);
        }
        return next_number_token(st, index);
    }
    else if st.starts_with(st.pos, b"true")
    {
        st.pos = st.pos.wrapping_add(4);
        return Token::boolean(true, index);
    }
    else if st.starts_with(st.pos, b"false")
    {
        st.pos = st.pos.wrapping_add(5);
        return Token::boolean(false, index);
    }
    else if st.starts_with(st.pos, b"null")
    {
        st.pos = st.pos.wrapping_add(4);
        return Token::simple(TokenType::Null, index);
    }
    else if decode_invalid && st.is_invalid_number()
    {
        return next_number_token(st, index);
    }

    Token::error(ERROR_INVALID_TOKEN, index)
}

unsafe fn decode_descend(l: *mut lua_State, st: &mut ParseState, slots: c_int) -> Result<(), DecodeError>
{
    st.current_depth = st.current_depth.wrapping_add(1);
    if st.current_depth <= (*st.cfg).decode_max_depth && lua_checkstack(l, slots) != 0
    {
        return Ok(());
    }
    Err(DecodeError::Nested { depth: st.current_depth, position: st.pos as c_int })
}

#[derive(Copy, Clone)]
enum DecodeFrame
{
    Object,
    Array
    {
        index: c_int,
    },
}

unsafe fn push_token_string(l: *mut lua_State, st: &mut ParseState, token: &Token)
{
    let tmp_ptr = (*st.tmp).as_ptr();
    lua_pushlstring(l, tmp_ptr.cast::<c_char>(), token.string_len);
}

/// Iterative equivalent of the original recursive parser. The heap frame
/// stack keeps the native stack usage constant even at the default maximum
/// nesting depth in unoptimized debug builds.
unsafe fn decode_value(l: *mut lua_State, st: &mut ParseState) -> Result<(), DecodeError>
{
    let mut frames: Vec<DecodeFrame> = Vec::new();
    let mut token = next_token(st);
    // 0 = process current token as a value; 1 = attach completed value.
    let mut mode: u8 = 0;

    loop
    {
        if mode == 0
        {
            match token.ttype
            {
                TokenType::String =>
                {
                    push_token_string(l, st, &token);
                    mode = 1;
                }
                TokenType::Number =>
                {
                    lua_pushnumber(l, token.number);
                    mode = 1;
                }
                TokenType::Integer =>
                {
                    lua_pushinteger(l, token.integer);
                    mode = 1;
                }
                TokenType::Boolean =>
                {
                    lua_pushboolean(l, token.boolean);
                    mode = 1;
                }
                TokenType::Null =>
                {
                    lua_pushlightuserdata(l, ptr::null_mut());
                    mode = 1;
                }
                TokenType::ObjBegin =>
                {
                    decode_descend(l, st, 3)?;
                    newtable(l);

                    token = next_token(st);
                    if token.ttype == TokenType::ObjEnd
                    {
                        st.current_depth = st.current_depth.wrapping_sub(1);
                        mode = 1;
                    }
                    else
                    {
                        if token.ttype != TokenType::String
                        {
                            return Err(parse_error(&token, b"object key string\0"));
                        }
                        push_token_string(l, st, &token);

                        token = next_token(st);
                        if token.ttype != TokenType::Colon
                        {
                            return Err(parse_error(&token, b"colon\0"));
                        }

                        token = next_token(st);
                        frames.push(DecodeFrame::Object);
                    }
                }
                TokenType::ArrBegin =>
                {
                    decode_descend(l, st, 2)?;
                    newtable(l);

                    if (*st.cfg).decode_array_with_array_mt != 0
                    {
                        lua_pushlightuserdata(l, array_sentinel_key());
                        lua_rawget(l, LUA_REGISTRYINDEX);
                        lua_setmetatable(l, -2);
                    }

                    token = next_token(st);
                    if token.ttype == TokenType::ArrEnd
                    {
                        st.current_depth = st.current_depth.wrapping_sub(1);
                        mode = 1;
                    }
                    else
                    {
                        frames.push(DecodeFrame::Array { index: 1 });
                    }
                }
                _ =>
                {
                    return Err(parse_error(&token, b"value\0"));
                }
            }
        }

        if mode == 1
        {
            // Attach the completed value to its parent, or finish the root.
            loop
            {
                let Some(top) = frames.last().copied()
                else
                {
                    return Ok(());
                };

                match top
                {
                    DecodeFrame::Object =>
                    {
                        lua_rawset(l, -3);

                        token = next_token(st);
                        if token.ttype == TokenType::ObjEnd
                        {
                            frames.pop();
                            st.current_depth = st.current_depth.wrapping_sub(1);
                            continue;
                        }

                        if token.ttype != TokenType::Comma
                        {
                            return Err(parse_error(&token, b"comma or object end\0"));
                        }

                        token = next_token(st);
                        if token.ttype != TokenType::String
                        {
                            return Err(parse_error(&token, b"object key string\0"));
                        }
                        push_token_string(l, st, &token);

                        token = next_token(st);
                        if token.ttype != TokenType::Colon
                        {
                            return Err(parse_error(&token, b"colon\0"));
                        }

                        token = next_token(st);
                        mode = 0;
                        break;
                    }
                    DecodeFrame::Array { index } =>
                    {
                        lua_rawseti(l, -2, index);

                        token = next_token(st);
                        if token.ttype == TokenType::ArrEnd
                        {
                            frames.pop();
                            st.current_depth = st.current_depth.wrapping_sub(1);
                            continue;
                        }

                        if token.ttype != TokenType::Comma
                        {
                            return Err(parse_error(&token, b"comma or array end\0"));
                        }

                        token = next_token(st);
                        if let Some(DecodeFrame::Array { index: current }) = frames.last_mut()
                        {
                            *current = index.wrapping_add(1);
                        }
                        mode = 0;
                        break;
                    }
                }
            }
        }
    }
}

unsafe fn inner_json_decode(l: *mut lua_State) -> c_int
{
    argcheck(l, lua_gettop(l) == 1, 1, b"expected 1 argument\0");
    let cfg = json_fetch_config(l);
    let mut json_len: usize = 0;
    let data = luaL_checklstring(l, 1, &mut json_len);

    if json_len >= 2
    {
        let b0 = *data.add(0) as u8;
        let b1 = *data.add(1) as u8;
        if b0 == 0 || b1 == 0
        {
            return luaL_error(l, b"JSON parser does not support UTF-16 or UTF-32\0".as_ptr().cast::<c_char>());
        }
    }

    let mut tmp: Vec<u8> = Vec::with_capacity(if json_len == 0 { 1023 } else { json_len });
    let tmp_ptr: *mut Vec<u8> = &mut tmp;
    let mut st = ParseState { data: data.cast::<u8>(), len: json_len, pos: 0, tmp: tmp_ptr, cfg, current_depth: 0 };

    if let Err(err) = decode_value(l, &mut st)
    {
        drop(tmp);
        return raise_decode_error(l, err);
    }

    let trailing = next_token(&mut st);
    if trailing.ttype != TokenType::End
    {
        let err = parse_error(&trailing, b"the end\0");
        drop(tmp);
        return raise_decode_error(l, err);
    }

    drop(tmp);
    1
}
lua_callback!(cb_decode, inner_json_decode);
