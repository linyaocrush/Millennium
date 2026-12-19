//! CSS root-block extraction, property parsing and color metadata JSON
//! generation. Linear byte scans preserve the original ECMAScript character
//! classes and greedy captures without a regular-expression runtime.

use crate::color;
use crate::util::{contains_subslice, push_json_string, split_getline_comma, trim_bytes, CssError};
use std::collections::BTreeMap;

fn regex_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn property_capture(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let key_end = line
        .iter()
        .position(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'-')
        .unwrap_or(line.len());
    if key_end == 0 || line.last() != Some(&b';') {
        return None;
    }
    let mut colon = key_end;
    while colon < line.len() && regex_space(line[colon]) {
        colon += 1;
    }
    if line.get(colon) != Some(&b':') {
        return None;
    }
    let end = line.len() - 1;
    let mut start = colon + 1;
    if start >= end || line[start..end].contains(&b';') {
        return None;
    }
    while start < end && regex_space(line[start]) {
        start += 1;
    }
    // The greedy whitespace prefix must leave at least one captured byte.
    if start == end {
        start -= 1;
    }
    Some((&line[..key_end], &line[start..end]))
}

fn metadata_capture<'a>(comment: &'a [u8], tag: &[u8]) -> Option<&'a [u8]> {
    for (offset, window) in comment.windows(tag.len()).enumerate() {
        if window != tag {
            continue;
        }
        let whitespace_start = offset + tag.len();
        let mut start = whitespace_start;
        while start < comment.len() && regex_space(comment[start]) {
            start += 1;
        }
        if start == whitespace_start {
            continue;
        }
        let end = comment[start..]
            .iter()
            .position(|byte| *byte == b'*')
            .map_or(comment.len(), |relative| start + relative);
        if start < end {
            return Some(&comment[start..end]);
        }
        if start - whitespace_start >= 2 {
            return Some(&comment[start - 1..end]);
        }
    }
    None
}

/// `head::css_parser::extract_root_block`.
pub fn extract_root_block(file_content: &[u8]) -> Vec<u8> {
    let Some(end) = file_content.iter().rposition(|byte| *byte == b'}') else {
        return Vec::new();
    };
    for (offset, window) in file_content[..end].windows(5).enumerate() {
        if window != b":root" {
            continue;
        }
        let mut opening = offset + 5;
        while opening < end && regex_space(file_content[opening]) {
            opening += 1;
        }
        if file_content.get(opening) == Some(&b'{') && opening < end {
            return file_content[opening + 1..end].to_vec();
        }
    }
    Vec::new()
}

/// `head::css_parser::parse_properties`.
pub fn parse_properties(
    block: &[u8],
) -> (
    BTreeMap<Vec<u8>, Vec<u8>>,
    BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
) {
    let mut properties: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    let mut property_map: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)> = BTreeMap::new();
    let mut last_comment: Vec<u8> = Vec::new();
    let mut in_comment = false;

    for raw_line in block.split(|&byte| byte == b'\n') {
        let line = trim_bytes(raw_line);
        if line.is_empty() {
            continue;
        }

        if line.starts_with(b"/*") {
            last_comment.clear();
            in_comment = true;
        }

        if in_comment {
            last_comment.extend_from_slice(line);
            last_comment.push(b'\n');
            if contains_subslice(line, b"*/") {
                in_comment = false;
            }
            continue;
        }

        if let Some((key, value)) = property_capture(line) {
            let prop_name = key.to_vec();
            let prop_value = trim_bytes(value).to_vec();
            properties.insert(prop_name.clone(), prop_value);

            let mut name: Vec<u8> = Vec::new();
            let mut description: Vec<u8> = Vec::new();
            if !last_comment.is_empty() {
                if let Some(value) = metadata_capture(&last_comment, b"@name") {
                    name = trim_bytes(value).to_vec();
                }
                if let Some(value) = metadata_capture(&last_comment, b"@description") {
                    description = trim_bytes(value).to_vec();
                }
                last_comment.clear();
            }
            property_map.insert(prop_name, (name, description));
        }
    }

    (properties, property_map)
}

/// `head::css_parser::generate_color_metadata`, returning compact JSON text.
pub fn generate_color_metadata(
    properties: &BTreeMap<Vec<u8>, Vec<u8>>,
    property_map: &BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
) -> Result<Vec<u8>, CssError> {
    let mut out: Vec<u8> = Vec::new();
    out.push(b'[');
    let mut first = true;

    for (prop, value) in properties {
        let expanded = color::expand_shorthand_hex(value);
        let color_type = color::parse_color(&expanded);
        if color_type == color::unknown_type() {
            continue;
        }

        let metadata = property_map.get(prop);
        let name = metadata
            .map(|(name, _)| name.as_slice())
            .filter(|name| !name.is_empty());
        let description = metadata
            .map(|(_, description)| description.as_slice())
            .filter(|description| !description.is_empty());
        let hex = color::convert_to_hex(&expanded, color_type)?.unwrap_or_default();

        if !first {
            out.push(b',');
        }
        first = false;
        out.extend_from_slice(b"{\"color\":");
        push_json_string(&mut out, prop);
        out.extend_from_slice(b",\"name\":");
        match name {
            Some(name) => push_json_string(&mut out, name),
            None => out.extend_from_slice(b"null"),
        }
        out.extend_from_slice(b",\"description\":");
        match description {
            Some(description) => push_json_string(&mut out, description),
            None => out.extend_from_slice(b"null"),
        }
        out.extend_from_slice(b",\"type\":");
        out.extend_from_slice(color_type.to_string().as_bytes());
        out.extend_from_slice(b",\"defaultColor\":");
        push_json_string(&mut out, &hex);
        out.push(b'}');
    }

    out.push(b']');
    Ok(out)
}

fn path_from_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        return Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes)));
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes)
            .ok()
            .map(std::path::PathBuf::from)
    }
}

/// `head::css_parser::parse_root_colors`, returning compact JSON text.
pub fn parse_root_colors(path: &[u8]) -> Result<Vec<u8>, CssError> {
    let Some(path) = path_from_bytes(path) else {
        return Ok(b"[]".to_vec());
    };
    let Ok(content) = std::fs::read(&path) else {
        return Ok(b"[]".to_vec());
    };

    let root_block = extract_root_block(&content);
    if root_block.is_empty() {
        return Ok(b"[]".to_vec());
    }

    let (properties, property_map) = parse_properties(&root_block);
    generate_color_metadata(&properties, &property_map)
}

/// Kept for symmetry with the `try_raw_parse` comma tokenizer tests.
#[allow(dead_code)]
fn token_count(input: &[u8]) -> usize {
    split_getline_comma(input).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{
        decode_properties, decode_property_map, encode_properties, encode_property_map,
    };

    fn s(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn extract_root_block_cases() {
        assert_eq!(
            s(extract_root_block(b":root { --a: #fff; }")),
            " --a: #fff; "
        );
        assert_eq!(
            s(extract_root_block(b"  x\n:root  \t\n { --a: #fff; }")),
            " --a: #fff; "
        );
        assert_eq!(
            s(extract_root_block(
                b":root { --a: #111; }\n.other { color: blue; }\n:root { --b: #222; }\n"
            )),
            " --a: #111; }\n.other { color: blue; }\n:root { --b: #222; "
        );
        assert_eq!(s(extract_root_block(b":root { --a: #fff;")), "");
        assert_eq!(s(extract_root_block(b":root {}")), "");
        assert_eq!(s(extract_root_block(b":root {   \n }")), "   \n ");
        assert_eq!(s(extract_root_block(b":ROOT { --a: #fff; }")), "");
        assert_eq!(s(extract_root_block(b":root\xC2\xA0{ --a: #fff; }")), "");
        assert_eq!(s(extract_root_block(b":root\n/*x*/\n{ --a: #fff; }")), "");
        assert_eq!(
            s(extract_root_block(
                ":root {\r\n  --a: #fff;\r\n}\r\n".as_bytes()
            )),
            "\r\n  --a: #fff;\r\n"
        );
        assert_eq!(s(extract_root_block(b":root { a { b } } }")), " a { b } } ");
        assert_eq!(
            extract_root_block(&[b':', b'r', b'o', b'o', b't', b' ', b'{', 0xff, b'}']),
            &[0xff]
        );
    }

    #[test]
    fn parse_properties_comments_and_metadata() {
        let block =
            b"/*\n * @name Primary Color\n * @description The main color\n */\n--primary: #fff;\n";
        let (properties, property_map) = parse_properties(block);
        assert_eq!(properties.get(&b"--primary"[..]).unwrap(), b"#fff");
        assert_eq!(
            property_map.get(&b"--primary"[..]).unwrap(),
            &(b"Primary Color".to_vec(), b"The main color".to_vec())
        );

        let plain = b"/*\n@name Foo\n@description Bar\n*/\n--x: #fff;";
        let (_, plain_map) = parse_properties(plain);
        assert_eq!(
            plain_map.get(&b"--x"[..]).unwrap(),
            &(b"Foo\n@description Bar".to_vec(), b"Bar".to_vec())
        );

        let duplicates = b"/* @name First */\n--a: #111;\n--a: #222;";
        let (dup_props, dup_map) = parse_properties(duplicates);
        assert_eq!(dup_props.get(&b"--a"[..]).unwrap(), b"#222");
        assert_eq!(dup_map.get(&b"--a"[..]).unwrap(), &(Vec::new(), Vec::new()));

        let unclosed = b"/* @name Lost\n--lost: #fff;\n--lost2: #000;";
        let (unclosed_props, _) = parse_properties(unclosed);
        assert!(unclosed_props.is_empty());

        let empty_value = b"--a: ;\n--b:   ;\n--c:;";
        let (empty_props, _) = parse_properties(empty_value);
        assert_eq!(empty_props.get(&b"--a"[..]).unwrap(), b"");
        assert_eq!(empty_props.get(&b"--b"[..]).unwrap(), b"");
        assert!(!empty_props.contains_key(&b"--c"[..]));

        let cr_only = b"--a: #fff;\r--b: #000;\r";
        assert!(parse_properties(cr_only).0.is_empty());

        let crlf = b"--a: #fff;\r\n--b: #000;\r\n";
        assert_eq!(parse_properties(crlf).0.len(), 2);

        let long_no_semicolon = [b"--long: ".as_slice(), &vec![b'b'; 4096][..]].concat();
        assert!(parse_properties(&long_no_semicolon).0.is_empty());
        let long_no_colon = vec![b'a'; 4096];
        assert!(parse_properties(&long_no_colon).0.is_empty());
    }

    #[test]
    fn generate_color_metadata_matches_expected_json() {
        let mut properties = BTreeMap::new();
        properties.insert(b"--hex6".to_vec(), b"#ff0000".to_vec());
        properties.insert(b"--hex3".to_vec(), b"#abc".to_vec());
        properties.insert(b"--unknown".to_vec(), b"not-a-color".to_vec());
        properties.insert(b"--rgb".to_vec(), b"rgb(10, 20, 30)".to_vec());
        properties.insert(b"--rgba".to_vec(), b"rgba(10, 20, 30, 0.50)".to_vec());
        let mut property_map = BTreeMap::new();
        property_map.insert(b"--hex6".to_vec(), (b"Red".to_vec(), b"Main red".to_vec()));
        property_map.insert(b"--hex3".to_vec(), (b"Short".to_vec(), Vec::new()));
        property_map.insert(
            b"--unknown".to_vec(),
            (b"Skipped".to_vec(), b"Ignored".to_vec()),
        );

        let json = s(generate_color_metadata(&properties, &property_map).unwrap());
        assert_eq!(
            json,
            "[{\"color\":\"--hex3\",\"name\":\"Short\",\"description\":null,\"type\":5,\"defaultColor\":\"#aabbcc\"},\
             {\"color\":\"--hex6\",\"name\":\"Red\",\"description\":\"Main red\",\"type\":5,\"defaultColor\":\"#ff0000\"},\
             {\"color\":\"--rgb\",\"name\":null,\"description\":null,\"type\":2,\"defaultColor\":\"#0a141e\"},\
             {\"color\":\"--rgba\",\"name\":null,\"description\":null,\"type\":4,\"defaultColor\":\"#0a141e00\"}]"
        );

        let mut bad = BTreeMap::new();
        bad.insert(b"--a".to_vec(), b"rgb(abc, 1, 2)".to_vec());
        assert!(matches!(
            generate_color_metadata(&bad, &BTreeMap::new()),
            Err(CssError::InvalidArgument(_))
        ));
    }

    #[test]
    fn parse_root_colors_file_behaviors() {
        let missing = std::env::temp_dir().join("millennium-css-parser-rs-definitely-missing.css");
        assert_eq!(
            s(parse_root_colors(missing.to_string_lossy().as_bytes()).unwrap()),
            "[]"
        );

        let path = std::env::temp_dir().join(format!(
            "millennium-css-parser-rs-test-{}.css",
            std::process::id()
        ));
        std::fs::write(
            &path,
            b":root {\n  /* @name Accent */\n  --accent: #66c0f4;\n  --short: #abc;\n}\n",
        )
        .unwrap();
        let json = s(parse_root_colors(path.to_string_lossy().as_bytes()).unwrap());
        assert_eq!(
            json,
            "[{\"color\":\"--accent\",\"name\":\"Accent\",\"description\":null,\"type\":5,\"defaultColor\":\"#66c0f4\"},\
             {\"color\":\"--short\",\"name\":null,\"description\":null,\"type\":5,\"defaultColor\":\"#aabbcc\"}]"
        );
        let _ = std::fs::remove_file(&path);

        let bad_path = std::env::temp_dir().join(format!(
            "millennium-css-parser-rs-bad-{}.css",
            std::process::id()
        ));
        std::fs::write(&bad_path, b":root { --bad: rgb(abc, 1, 2); }").unwrap();
        assert!(matches!(
            parse_root_colors(bad_path.to_string_lossy().as_bytes()),
            Err(CssError::InvalidArgument(_))
        ));
        let _ = std::fs::remove_file(&bad_path);
    }

    #[test]
    fn map_codec_helpers_are_exercised() {
        let mut map = BTreeMap::new();
        map.insert(b"--a".to_vec(), b"#fff".to_vec());
        let decoded = decode_properties(&encode_properties(&map)).unwrap();
        assert_eq!(decoded, map);
        let mut pm = BTreeMap::new();
        pm.insert(b"--a".to_vec(), (b"N".to_vec(), b"D".to_vec()));
        assert_eq!(decode_property_map(&encode_property_map(&pm)).unwrap(), pm);
        assert_eq!(token_count(b"1, 2, 3"), 3);
        assert_eq!(s(trim_bytes(b" x ").to_vec()), "x");
    }
}
