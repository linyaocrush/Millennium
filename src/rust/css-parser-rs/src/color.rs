//! Color parsing/conversion helpers matching the original C++ implementation
//! byte-for-byte.

use crate::util::{
    contains_subslice, cpp_stoi, cpp_substr, format_hex2, split_getline_comma, CssError,
};

pub(crate) fn raw_rgb_type() -> i32 {
    1
}

pub(crate) fn rgb_type() -> i32 {
    2
}

pub(crate) fn raw_rgba_type() -> i32 {
    3
}

pub(crate) fn rgba_type() -> i32 {
    4
}

pub(crate) fn hex_type() -> i32 {
    5
}

pub(crate) fn unknown_type() -> i32 {
    6
}

/// `head::css_parser::convert_from_hex`.
pub fn convert_from_hex(color: &[u8], color_type: i32) -> Result<Option<Vec<u8>>, CssError> {
    if color_type == unknown_type() {
        return Ok(None);
    }

    let hex: &[u8] = if color.first() == Some(&b'#') {
        &color[1..]
    } else {
        color
    };

    let r = cpp_stoi(cpp_substr(hex, 0, 2)?, 16)?;
    let g = cpp_stoi(cpp_substr(hex, 2, 2)?, 16)?;
    let b = cpp_stoi(cpp_substr(hex, 4, 2)?, 16)?;

    match color_type {
        value if value == raw_rgb_type() => {
            let mut out = Vec::new();
            out.extend_from_slice(format!("{}, {}, {}", r, g, b).as_bytes());
            Ok(Some(out))
        }
        value if value == rgb_type() => {
            let mut out = Vec::new();
            out.extend_from_slice(format!("rgb({}, {}, {})", r, g, b).as_bytes());
            Ok(Some(out))
        }
        value if value == raw_rgba_type() || value == rgba_type() => {
            let alpha: f64 = if hex.len() == 8 {
                cpp_stoi(cpp_substr(hex, 6, 2)?, 16)? as f64 / 255.0
            } else {
                1.0
            };
            let text = if color_type == raw_rgba_type() {
                format!("{}, {}, {}, {:.2}", r, g, b, alpha)
            } else {
                format!("rgba({}, {}, {}, {:.2})", r, g, b, alpha)
            };
            Ok(Some(text.into_bytes()))
        }
        _ => {
            let mut out = Vec::with_capacity(hex.len() + 1);
            out.push(b'#');
            out.extend_from_slice(hex);
            Ok(Some(out))
        }
    }
}

/// `head::css_parser::convert_to_hex`.
pub fn convert_to_hex(color: &[u8], color_type: i32) -> Result<Option<Vec<u8>>, CssError> {
    if color_type == hex_type() {
        return Ok(Some(color.to_vec()));
    }

    let value_string: &[u8] = if color_type == rgb_type() || color_type == rgba_type() {
        let start = match color.iter().position(|&byte| byte == b'(') {
            Some(index) => index + 1,
            // `npos + 1` wraps to 0 for size_t.
            None => 0,
        };
        let end = match color.iter().position(|&byte| byte == b')') {
            Some(index) => index,
            None => usize::MAX,
        };
        let count = end.wrapping_sub(start);
        cpp_substr(color, start, count)?
    } else {
        color
    };

    let mut values: Vec<i32> = Vec::new();
    for token in split_getline_comma(value_string) {
        values.push(cpp_stoi(token, 10)?);
    }

    if color_type == raw_rgb_type() || color_type == rgb_type() {
        if values.len() < 3 {
            return Err(CssError::invalid("not enough color components"));
        }
        let text = format!(
            "#{}{}{}",
            format_hex2(values[0]),
            format_hex2(values[1]),
            format_hex2(values[2])
        );
        return Ok(Some(text.into_bytes()));
    }

    if color_type == raw_rgba_type() || color_type == rgba_type() {
        if values.len() < 4 {
            return Err(CssError::invalid("not enough color components"));
        }
        let alpha = (f64::from(values[3]) * 255.0) as i32;
        let text = format!(
            "#{}{}{}{}",
            format_hex2(values[0]),
            format_hex2(values[1]),
            format_hex2(values[2]),
            format_hex2(alpha)
        );
        return Ok(Some(text.into_bytes()));
    }

    Ok(None)
}

/// `head::css_parser::expand_shorthand_hex`.
pub fn expand_shorthand_hex(short_hex: &[u8]) -> Vec<u8> {
    if short_hex.len() == 4 && short_hex[0] == b'#' {
        let mut out = Vec::with_capacity(7);
        out.push(b'#');
        for &byte in &short_hex[1..] {
            out.push(byte);
            out.push(byte);
        }
        out
    } else {
        short_hex.to_vec()
    }
}

/// `head::css_parser::try_raw_parse`.
pub fn try_raw_parse(color: &[u8]) -> i32 {
    if !contains_subslice(color, b", ") {
        return unknown_type();
    }
    let count = split_getline_comma(color).len();
    if count == 3 {
        raw_rgb_type()
    } else if count == 4 {
        raw_rgba_type()
    } else {
        unknown_type()
    }
}

/// `head::css_parser::parse_color`.
pub fn parse_color(color: &[u8]) -> i32 {
    if color.starts_with(b"rgb(") {
        return rgb_type();
    }
    if color.starts_with(b"rgba(") {
        return rgba_type();
    }
    if color.starts_with(b"#") {
        return hex_type();
    }
    try_raw_parse(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn convert_from_hex_basic_and_alpha() {
        assert_eq!(
            s(convert_from_hex(b"#ff0080", raw_rgb_type())
                .unwrap()
                .unwrap()),
            "255, 0, 128"
        );
        assert_eq!(
            s(convert_from_hex(b"ff0080", rgb_type()).unwrap().unwrap()),
            "rgb(255, 0, 128)"
        );
        assert_eq!(
            s(convert_from_hex(b"#ff0080", hex_type()).unwrap().unwrap()),
            "#ff0080"
        );
        assert_eq!(
            s(convert_from_hex(b"10203000", rgba_type()).unwrap().unwrap()),
            "rgba(16, 32, 48, 0.00)"
        );
        assert_eq!(
            s(convert_from_hex(b"102030ff", raw_rgba_type())
                .unwrap()
                .unwrap()),
            "16, 32, 48, 1.00"
        );
        assert_eq!(
            s(convert_from_hex(b"1020307f", rgba_type()).unwrap().unwrap()),
            "rgba(16, 32, 48, 0.50)"
        );
        assert_eq!(
            s(convert_from_hex(b"10203080", rgba_type()).unwrap().unwrap()),
            "rgba(16, 32, 48, 0.50)"
        );
        assert_eq!(
            s(convert_from_hex(b"#12345", hex_type()).unwrap().unwrap()),
            "#12345"
        );
        assert_eq!(
            s(convert_from_hex(b" 12345", raw_rgb_type())
                .unwrap()
                .unwrap()),
            "1, 35, 69"
        );
        assert_eq!(
            s(convert_from_hex(b"#0a0b0c", rgba_type()).unwrap().unwrap()),
            "rgba(10, 11, 12, 1.00)"
        );
        assert_eq!(convert_from_hex(b"#xyz", unknown_type()).unwrap(), None);
        assert_eq!(convert_from_hex(b"", unknown_type()).unwrap(), None);
    }

    #[test]
    fn convert_from_hex_error_types() {
        assert!(matches!(
            convert_from_hex(b"abc", hex_type()),
            Err(CssError::OutOfRange(_))
        ));
        assert!(matches!(
            convert_from_hex(b"", rgb_type()),
            Err(CssError::InvalidArgument(_))
        ));
        assert!(matches!(
            convert_from_hex(b"0x1234", hex_type()),
            Err(CssError::InvalidArgument(_))
        ));
        assert!(matches!(
            convert_from_hex(b"zzzzzz", rgb_type()),
            Err(CssError::InvalidArgument(_))
        ));
        assert_eq!(convert_from_hex(b"abc", unknown_type()).unwrap(), None);
    }

    #[test]
    fn convert_to_hex_forms_and_rounding_behavior() {
        assert_eq!(
            s(convert_to_hex(b"rgb(255, 0, 128)", rgb_type())
                .unwrap()
                .unwrap()),
            "#ff0080"
        );
        assert_eq!(
            s(convert_to_hex(b"255, 0, 128", raw_rgb_type())
                .unwrap()
                .unwrap()),
            "#ff0080"
        );
        assert_eq!(
            s(convert_to_hex(b"xx(1, 2, 3)yy", rgb_type())
                .unwrap()
                .unwrap()),
            "#010203"
        );
        assert_eq!(
            s(convert_to_hex(b"12)34(56, 7, 8", rgb_type())
                .unwrap()
                .unwrap()),
            "#380708"
        );
        assert_eq!(
            s(convert_to_hex(b"10, 20, 30, -1", raw_rgba_type())
                .unwrap()
                .unwrap()),
            "#0a141e-ff"
        );
        assert_eq!(
            s(convert_to_hex(b"1, 2, 3, 2", raw_rgba_type())
                .unwrap()
                .unwrap()),
            "#0102031fe"
        );
        assert_eq!(
            s(convert_to_hex(b"rgba(10, 20, 30, 0.50)", rgba_type())
                .unwrap()
                .unwrap()),
            "#0a141e00"
        );
        assert_eq!(
            s(convert_to_hex(b"anything", hex_type()).unwrap().unwrap()),
            "anything"
        );
        assert_eq!(convert_to_hex(b"1, 2, 3", unknown_type()).unwrap(), None);
        assert_eq!(convert_to_hex(b"", unknown_type()).unwrap(), None);
        assert!(matches!(
            convert_to_hex(b"rgb(abc, 1, 2)", rgb_type()),
            Err(CssError::InvalidArgument(_))
        ));
        assert!(matches!(
            convert_to_hex(b"1, 2, 3, 99999999999999999999", rgba_type()),
            Err(CssError::OutOfRange(_))
        ));
    }

    #[test]
    fn shorthand_and_type_detection() {
        assert_eq!(s(expand_shorthand_hex(b"#abc")), "#aabbcc");
        assert_eq!(s(expand_shorthand_hex(b"#ABC")), "#AABBCC");
        assert_eq!(s(expand_shorthand_hex(b"#1234")), "#1234");
        assert_eq!(s(expand_shorthand_hex(b"abc")), "abc");

        assert_eq!(parse_color(b"rgb(1, 2, 3)"), rgb_type());
        assert_eq!(parse_color(b"rgba(1, 2, 3, 0.5)"), rgba_type());
        assert_eq!(parse_color(b"#fff"), hex_type());
        assert_eq!(parse_color(b"1, 2, 3"), raw_rgb_type());
        assert_eq!(parse_color(b"1, 2, 3, 4"), raw_rgba_type());
        assert_eq!(parse_color(b"1,2,3"), unknown_type());
        assert_eq!(try_raw_parse(b"1, 2, 3,"), raw_rgb_type());
        assert_eq!(try_raw_parse(b"1, 2, 3, 4,"), raw_rgba_type());
        assert_eq!(try_raw_parse(b"rgb(1, 2, 3)"), raw_rgb_type());
        assert_eq!(try_raw_parse(b" , , "), raw_rgb_type());
        assert_eq!(try_raw_parse(b"1, 2"), unknown_type());
    }
}
