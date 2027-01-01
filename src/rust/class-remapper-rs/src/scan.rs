//! Steam UI file discovery and class scanning without per-file FFI or token copies.

use m_ffi::MError;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
thread_local! { static COUNTS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) }; }
#[cfg(test)]
pub(crate) fn take_counts() -> (usize, usize) {
    COUNTS.with(|counts| counts.replace((0, 0)))
}

pub(crate) fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf, MError> {
    if bytes.is_empty() || bytes.contains(&0) {
        return Err(MError::invalid_input("empty or invalid scanner path"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes)
            .map(PathBuf::from)
            .map_err(|_| MError::invalid_input("scanner path is not UTF-8"))
    }
}

pub(crate) fn visit_steam_ui(root: &Path, mut visit: impl FnMut(&[u8])) {
    let Ok(index) = fs::read(root.join("index.html")) else {
        return;
    };
    #[cfg(test)]
    COUNTS.with(|counts| {
        let (reads, scans) = counts.get();
        counts.set((reads + 1, scans));
    });
    // Retain the existing exact marker check, including its quoting rules.
    if !index
        .windows(b"type=\"module\"".len())
        .any(|part| part == b"type=\"module\"")
    {
        return;
    }
    visit_directory(root, &mut visit);
}

pub(crate) fn visit_directory(root: &Path, mut visit: impl FnMut(&[u8])) {
    let mut directories = vec![root.to_owned()];
    let mut content = Vec::new();
    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                break;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                directories.push(path);
            } else if (kind.is_file() || (kind.is_symlink() && path.is_file()))
                && path.extension().is_some_and(|extension| extension == "css")
            {
                // Reuse the allocation across files. Do not follow directory
                // symlinks, matching recursive_directory_iterator's defaults.
                use std::io::Read;
                content.clear();
                if let Ok(mut file) = fs::File::open(path) {
                    #[cfg(test)]
                    COUNTS.with(|counts| {
                        let (reads, scans) = counts.get();
                        counts.set((reads + 1, scans + 1));
                    });
                    let _ = file.read_to_end(&mut content);
                    crate::remapper::visit_class_tokens(&content, &mut visit);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct Fixture(pub PathBuf);
    impl Fixture {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "millennium-class-scan-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("nested")).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn module_detection_directory_rules_and_byte_scanning_are_preserved() {
        let fixture = Fixture::new();
        fs::write(
            fixture.0.join("nested/theme.css"),
            b".alpha .beta {x:' .hidden ';} /*.comment*/ .alpha .\xff",
        )
        .unwrap();
        fs::write(fixture.0.join("ignored.CSS"), b".wrong").unwrap();
        fs::write(fixture.0.join("ignored.js"), b".wrong").unwrap();
        let collect = || {
            let mut found = BTreeSet::new();
            visit_steam_ui(&fixture.0, |token| {
                found.insert(token.to_vec());
            });
            found
        };
        assert!(collect().is_empty());
        fs::write(
            fixture.0.join("index.html"),
            b"<script defer src='x.js'></script>",
        )
        .unwrap();
        assert!(collect().is_empty());
        fs::write(
            fixture.0.join("index.html"),
            b"<script type=\"module\" src='x.js'></script>",
        )
        .unwrap();
        assert_eq!(
            collect(),
            [b"alpha".to_vec(), b"beta".to_vec()].into_iter().collect()
        );
    }
}
