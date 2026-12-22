//! Command-line tokenization and quoting.
//!
//! This module is a behavior-preserving port of `src/util/cmdline_parser.cc`.
//! All processing is byte-oriented so arbitrary non-UTF-8 command lines round
//! trip exactly like the original `std::string` implementation.

/// Split a command line until the first NUL byte.
///
/// Quotes are removed. On Windows only `"` starts/ends a quoted section; on
/// other platforms both `"` and `'` do. Whitespace is a literal space, and
/// empty tokens are skipped (matching the original parser).
pub fn parse(input: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let end = input.iter().position(|&b| b == 0).unwrap_or(input.len());
    let input = &input[..end];

    let mut exec = Vec::new();
    let mut params = Vec::new();
    let mut token = Vec::new();
    let mut in_quotes = false;
    let mut quote_char = 0u8;
    let mut first = true;

    for &c in input {
        if is_quote_char(c) && (!in_quotes || c == quote_char) {
            quote_char = if in_quotes { 0 } else { c };
            in_quotes = !in_quotes;
            continue;
        }
        if c == b' ' && !in_quotes {
            if !token.is_empty() {
                flush(&mut token, &mut first, &mut exec, &mut params);
            }
            continue;
        }
        token.push(c);
    }
    if !token.is_empty() {
        flush(&mut token, &mut first, &mut exec, &mut params);
    }

    (exec, params)
}

fn is_quote_char(c: u8) -> bool {
    if cfg!(windows) {
        c == b'"'
    } else {
        c == b'"' || c == b'\''
    }
}

fn flush(token: &mut Vec<u8>, first: &mut bool, exec: &mut Vec<u8>, params: &mut Vec<Vec<u8>>) {
    let value = std::mem::take(token);
    if *first {
        *exec = value;
        *first = false;
    } else {
        params.push(value);
    }
}

/// Quote a single command-line token for the current platform.
pub fn quote_token(token: &[u8]) -> Vec<u8> {
    if cfg!(windows) {
        if token.iter().any(|&c| c == b' ' || c == b'=') {
            let mut out = Vec::with_capacity(token.len() + 2);
            out.push(b'"');
            out.extend_from_slice(token);
            out.push(b'"');
            return out;
        }
        return token.to_vec();
    }

    if !token
        .iter()
        .any(|&c| matches!(c, b' ' | b'\t' | b'"' | b'\''))
    {
        return token.to_vec();
    }

    let mut out = Vec::with_capacity(token.len() + 2);
    out.push(b'"');
    for &c in token {
        if c == b'"' || c == b'\\' {
            out.push(b'\\');
        }
        out.push(c);
    }
    out.push(b'"');
    out
}

/// Encode `(exec, params)` as a length-prefixed binary blob:
/// `u32 exec_len`, `exec`, `u32 param_count`, then `u32 len` + bytes per param.
pub fn encode_parsed(exec: &[u8], params: &[Vec<u8>]) -> Result<Vec<u8>, &'static str> {
    let exec_len = u32::try_from(exec.len()).map_err(|_| "cmdline: executable too long")?;
    let count = u32::try_from(params.len()).map_err(|_| "cmdline: too many parameters")?;
    let mut out = Vec::with_capacity(8 + exec.len());
    out.extend_from_slice(&exec_len.to_le_bytes());
    out.extend_from_slice(exec);
    out.extend_from_slice(&count.to_le_bytes());
    for param in params {
        let len = u32::try_from(param.len()).map_err(|_| "cmdline: parameter too long")?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(param);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_basic_tokens_and_drops_empty_ones() {
        let (exec, params) = parse(b"  steamwebhelper.exe   -cef    --flag  ");
        assert_eq!(exec, b"steamwebhelper.exe");
        assert_eq!(params, vec![b"-cef".to_vec(), b"--flag".to_vec()]);
    }

    #[test]
    fn strips_quotes_and_keeps_quoted_spaces() {
        let (exec, params) = parse(b"\"C:\\Program Files\\Steam\\steam.exe\" \"-path=x y\" tail");
        assert_eq!(exec, b"C:\\Program Files\\Steam\\steam.exe");
        assert_eq!(params, vec![b"-path=x y".to_vec(), b"tail".to_vec()]);
    }

    #[test]
    fn empty_quoted_token_is_dropped_like_original() {
        let (exec, params) = parse(b"cmd \"\" next");
        assert_eq!(exec, b"cmd");
        assert_eq!(params, vec![b"next".to_vec()]);
    }

    #[test]
    fn stops_at_nul_byte() {
        let (exec, params) = parse(b"cmd one\0 two");
        assert_eq!(exec, b"cmd");
        assert_eq!(params, vec![b"one".to_vec()]);
    }

    #[test]
    fn handles_unclosed_and_nested_style_quotes() {
        let (exec, params) = parse(b"cmd \"unclosed token");
        assert_eq!(exec, b"cmd");
        assert_eq!(params, vec![b"unclosed token".to_vec()]);

        let (exec, params) = parse(b"cmd \"a 'b' c\" d");
        assert_eq!(exec, b"cmd");
        if cfg!(windows) {
            assert_eq!(params, vec![b"a 'b' c".to_vec(), b"d".to_vec()]);
        } else {
            assert_eq!(params, vec![b"a b c".to_vec(), b"d".to_vec()]);
        }
    }

    #[test]
    fn quotes_tokens_per_platform() {
        let quoted = quote_token(b"a b");
        if cfg!(windows) {
            assert_eq!(quoted, b"\"a b\"");
            assert_eq!(quote_token(b"a=b"), b"\"a=b\"");
            assert_eq!(quote_token(b"plain"), b"plain");
        } else {
            assert_eq!(quoted, b"\"a b\"");
            assert_eq!(quote_token(b"a\"b"), b"\"a\\\"b\"");
            assert_eq!(quote_token(b"a\\b c"), b"\"a\\\\b c\"");
            assert_eq!(quote_token(b"a'b"), b"\"a'b\"");
            assert_eq!(quote_token(b"plain"), b"plain");
        }
    }

    #[test]
    fn encodes_parsed_blob() {
        let parsed = encode_parsed(b"cmd", &[b"a b".to_vec(), b"c".to_vec()]).unwrap();
        assert_eq!(&parsed[..4], &3u32.to_le_bytes());
        assert_eq!(&parsed[4..7], b"cmd");
        assert_eq!(&parsed[7..11], &2u32.to_le_bytes());
        assert_eq!(&parsed[11..15], &3u32.to_le_bytes());
        assert_eq!(&parsed[15..18], b"a b");
        assert_eq!(&parsed[18..22], &1u32.to_le_bytes());
        assert_eq!(&parsed[22..23], b"c");
    }
}
