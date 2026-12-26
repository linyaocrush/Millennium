//! ZIP archive entry path validation and lexical normalization.
//!
//! Behavior-preserving port of `normalize_entry_path` from
//! `src/util/zip.cc`. Rejects absolute paths, Windows drive prefixes and any
//! `..` component before extraction touches the filesystem.

/// Validate an archive entry path and return a normalized relative path.
///
/// Returns `None` for empty paths, leading `/` or `\`, Windows drive prefixes
/// (`C:`), or any `..` path component. `.` and empty components are removed;
/// backslashes are treated as separators.
pub fn normalize_entry_path(filename: &[u8]) -> Option<Vec<u8>> {
    if filename.is_empty() || filename[0] == b'/' || filename[0] == b'\\' {
        return None;
    }
    if filename.len() >= 2 && filename[0].is_ascii_alphabetic() && filename[1] == b':' {
        return None;
    }

    let mut normalized = filename.to_vec();
    for byte in &mut normalized {
        if *byte == b'\\' {
            *byte = b'/';
        }
    }

    let mut components: Vec<&[u8]> = Vec::new();
    for part in normalized.split(|&b| b == b'/') {
        if part.is_empty() || part == b"." {
            continue;
        }
        if part == b".." || part.contains(&0) {
            return None;
        }
        #[cfg(windows)]
        if part.contains(&b':') || part.ends_with(b".") || part.ends_with(b" ") {
            return None;
        }
        components.push(part);
    }

    if components.is_empty() {
        return Some(b".".to_vec());
    }

    let total_len: usize = components.iter().map(|part| part.len()).sum::<usize>()
        + components.len().saturating_sub(1);
    let mut out = Vec::with_capacity(total_len);
    for (index, component) in components.iter().enumerate() {
        if index > 0 {
            out.push(b'/');
        }
        out.extend_from_slice(component);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_paths() {
        assert_eq!(normalize_entry_path(b"hello.txt").unwrap(), b"hello.txt");
        assert_eq!(
            normalize_entry_path(b"nested/hello.txt").unwrap(),
            b"nested/hello.txt"
        );
        assert_eq!(
            normalize_entry_path(b"nested\\hello.txt").unwrap(),
            b"nested/hello.txt"
        );
        assert_eq!(normalize_entry_path(b"a//./b/./c").unwrap(), b"a/b/c");
        assert_eq!(normalize_entry_path(b"dir/").unwrap(), b"dir");
        assert_eq!(normalize_entry_path(b".").unwrap(), b".");
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        for bad in [
            &b""[..],
            b"/etc/passwd",
            b"\\windows\\system32",
            b"../outside.txt",
            b"a/../../outside.txt",
            b"..\\outside.txt",
            b"a/..",
            b"C:/Windows/win.ini",
            b"C:\\Windows\\win.ini",
            b"c:relative",
        ] {
            assert!(
                normalize_entry_path(bad).is_none(),
                "expected reject: {bad:?}"
            );
        }
    }

    #[test]
    fn does_not_reject_lookalike_names() {
        assert_eq!(
            normalize_entry_path(b"fakepaypal.com").unwrap(),
            b"fakepaypal.com"
        );
        #[cfg(not(windows))]
        assert_eq!(normalize_entry_path(b"...").unwrap(), b"...");
        assert_eq!(normalize_entry_path(b"a/..b/c").unwrap(), b"a/..b/c");
        #[cfg(not(windows))]
        assert_eq!(normalize_entry_path(b"a/.../c").unwrap(), b"a/.../c");
        #[cfg(windows)]
        for name in ["...", "a/.../c", "a/file.", "a/file ", "a/file:stream"] {
            assert!(normalize_entry_path(name.as_bytes()).is_none());
        }
        assert_eq!(normalize_entry_path(b"notes..txt").unwrap(), b"notes..txt");
    }
}
