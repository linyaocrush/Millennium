//! STAR decompression (LZ4-variant) extracted from the C++ engine.
//!
//! This module is a byte-for-byte port of the previous inline `star_decompress`
//! implementation, including overlapping match copy semantics and all size
//! guards.

use m_ffi::{try_alloc_zeroed, MError};

/// Maximum declared uncompressed size (64 MiB).
pub(crate) const STAR_DECOMPRESS_MAX: usize = 64 * 1024 * 1024;

fn read_u32_le(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

/// Decompress a STAR LZ4-variant stream.
///
/// The first four bytes are the little-endian declared output size. The
/// remaining stream consists of tokens: the high nibble is a literal length
/// (15 means extended by bytes summed until a byte != 255), followed by the
/// literal bytes, and (unless the stream ends after the literals) a 16-bit
/// little-endian match offset plus a match length encoded as `low nibble + 4`
/// (15 means extended). Matches are copied byte-by-byte, so overlapping copies
/// repeat patterns as in the original implementation.
pub(crate) fn star_decompress(src: &[u8]) -> Result<Vec<u8>, MError> {
    if src.len() < 4 {
        return Err(MError::invalid_input("star_decompress: input too short"));
    }

    let orig_size = read_u32_le(&src[0..4]) as usize;
    if orig_size > STAR_DECOMPRESS_MAX {
        return Err(MError::invalid_input(
            "star_decompress: decompressed size exceeds 64 MB limit",
        ));
    }

    let mut out = try_alloc_zeroed(orig_size)?;
    let mut ip: usize = 4;
    let ip_end = src.len();
    let mut op: usize = 0;
    let op_end = orig_size;

    while ip < ip_end {
        let token = src[ip];
        ip += 1;

        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            let max_lit_len = op_end - op;
            while ip < ip_end {
                let b = src[ip];
                ip += 1;
                lit_len += b as usize;

                // Bail if accumulator exceeds output buffer size, preventing
                // 32-bit size_t overflow (same guard as the C++ implementation).
                if lit_len > max_lit_len {
                    return Err(MError::invalid_input("star_decompress: literal overflow"));
                }
                if b != 255 {
                    break;
                }
            }
        }
        if lit_len > op_end - op || lit_len > ip_end - ip {
            return Err(MError::invalid_input("star_decompress: literal overflow"));
        }
        out[op..op + lit_len].copy_from_slice(&src[ip..ip + lit_len]);
        op += lit_len;
        ip += lit_len;

        if ip >= ip_end {
            break;
        }

        if ip_end - ip < 2 {
            return Err(MError::invalid_input(
                "star_decompress: truncated match offset",
            ));
        }
        let offset = u16::from_le_bytes([src[ip], src[ip + 1]]) as usize;
        ip += 2;
        if offset == 0 {
            return Err(MError::invalid_input("star_decompress: zero match offset"));
        }

        let mut match_len = (token & 0x0F) as usize + 4;
        if (token & 0x0F) == 15 {
            let max_match_len = op_end - op;
            while ip < ip_end {
                let b = src[ip];
                ip += 1;
                match_len += b as usize;

                // Same guard as above.
                if match_len > max_match_len {
                    return Err(MError::invalid_input("star_decompress: match overflow"));
                }
                if b != 255 {
                    break;
                }
            }
        }
        if match_len > op_end - op {
            return Err(MError::invalid_input("star_decompress: match overflow"));
        }

        if offset > op {
            return Err(MError::invalid_input(
                "star_decompress: invalid match offset",
            ));
        }

        // Seed the match from existing output, then double the initialized
        // prefix. Each copy reads only previously written bytes, preserving
        // the original forward-copy semantics for overlapping matches.
        let first = offset.min(match_len);
        out.copy_within(op - offset..op - offset + first, op);
        let mut copied = first;
        let end = op + match_len;
        while copied < match_len {
            let chunk = copied.min(match_len - copied);
            out.copy_within(op..op + chunk, op + copied);
            copied += chunk;
        }
        op = end;
    }

    out.truncate(op);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::M_ERR_INVALID_INPUT;

    #[test]
    fn decodes_literals_and_backreferences() {
        let literal = [5, 0, 0, 0, 0x50, b'h', b'e', b'l', b'l', b'o'];
        assert_eq!(star_decompress(&literal).unwrap(), b"hello");

        let repeated = [5, 0, 0, 0, 0x10, b'a', 1, 0];
        assert_eq!(star_decompress(&repeated).unwrap(), b"aaaaa");

        let overlap = [8, 0, 0, 0, 0x22, b'a', b'b', 2, 0];
        assert_eq!(star_decompress(&overlap).unwrap(), b"abababab");
    }

    #[test]
    fn decodes_extended_lengths_and_ignores_trailing_output_size() {
        let mut extended = vec![20, 0, 0, 0, 0xF0, 5];
        for i in 0..20u8 {
            extended.push(b'a' + i);
        }
        let decoded = star_decompress(&extended).unwrap();
        assert_eq!(decoded.len(), 20);
        assert_eq!(decoded[0], b'a');
        assert_eq!(decoded[19], b't');

        let extended_match = vec![104, 0, 0, 0, 0x10, b'x', 1, 0, 0x0F, 1, 0, 80];
        let decoded = star_decompress(&extended_match).unwrap();
        assert_eq!(decoded, vec![b'x'; 104]);
    }

    #[test]
    fn rejects_malformed_streams() {
        let expect_invalid = |data: &[u8]| {
            let err = star_decompress(data).unwrap_err();
            assert_eq!(err.code(), M_ERR_INVALID_INPUT, "data: {data:?}");
        };

        expect_invalid(&[]);
        expect_invalid(&[1, 2, 3]);
        expect_invalid(&[0x01, 0x00, 0x00, 0x04]); // 64 MB + 1
        expect_invalid(&[0x00, 0x00, 0x00, 0x04, 0xF0]);
        expect_invalid(&[2, 0, 0, 0, 0x50, b'h', b'e', b'l', b'l', b'o']);
        expect_invalid(&[1, 0, 0, 0, 0x10, b'a', 1]);
        expect_invalid(&[5, 0, 0, 0, 0x10, b'a', 0, 0]);
        expect_invalid(&[5, 0, 0, 0, 0x00, 1, 0]);
        expect_invalid(&[3, 0, 0, 0, 0x10, b'a', 1, 0]);
        expect_invalid(&[1, 0, 0, 0, 0xF0, 255, 255, 255]);
    }

    #[test]
    fn exactly_64mb_declared_is_accepted() {
        let exact = [0x00, 0x00, 0x00, 0x04];
        assert_eq!(star_decompress(&exact).unwrap(), Vec::<u8>::new());
    }
}
