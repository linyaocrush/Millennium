//! Incremental theme discovery. JSON bytes stay untouched so the C++ facade
//! can retain skin.json's member order in its ordered_json cache.

use core::ffi::{c_char, c_void};
use m_ffi::{MError, M_OK};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Borrowed theme data, valid until the next refresh or destruction of its scanner.
#[repr(C)]
pub struct MThemeScanEntry {
    pub native_data: *const u8,
    pub native_len: usize,
    pub json_data: *const u8,
    pub json_len: usize,
    /// One when this entry's skin.json must be reparsed by the caller.
    pub changed: u8,
}

#[derive(Debug, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    modified: Option<SystemTime>,
}

#[derive(Debug, PartialEq, Eq)]
struct Fingerprint {
    name: String,
    stamp: Option<FileStamp>,
}

pub(crate) struct CachedTheme {
    fingerprint: Fingerprint,
    json: Option<Vec<u8>>,
    changed: bool,
    revision: u64,
}

impl CachedTheme {
    pub(crate) fn name(&self) -> &str {
        &self.fingerprint.name
    }
    pub(crate) fn json(&self) -> Option<&[u8]> {
        self.json.as_deref()
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    fn can_reuse(&self, fingerprint: &Fingerprint) -> bool {
        self.fingerprint == *fingerprint
            // Metadata may succeed while reading temporarily fails. Retry
            // those files rather than caching their absence indefinitely.
            && (self.fingerprint.stamp.is_none() || self.json.is_some())
    }
}

#[derive(Default)]
pub(crate) struct ThemeScanner {
    root: Option<PathBuf>,
    entries: Vec<CachedTheme>,
    view: Vec<MThemeScanEntry>,
    revision: u64,
    runtime: crate::theme_runtime::ThemeRuntime,
    #[cfg(test)]
    files_read: usize,
}

fn fingerprint(root: &Path) -> Result<Vec<Fingerprint>, MError> {
    fs::create_dir_all(root).map_err(|error| MError::io(error.to_string()))?;
    let mut result = Vec::new();
    for entry in fs::read_dir(root).map_err(|error| MError::io(error.to_string()))? {
        let entry = entry.map_err(|error| MError::io(error.to_string()))?;
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // read_dir already carries the type on supported platforms. Only
        // symlinks need an extra lookup to retain the C++ follow-link behavior.
        if !kind.is_dir() && !(kind.is_symlink() && entry.path().is_dir()) {
            continue;
        }
        // The frontend and its JSON transport require UTF-8 theme names.
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let stamp = fs::metadata(entry.path().join("skin.json"))
            .ok()
            .filter(fs::Metadata::is_file)
            .map(|metadata| FileStamp {
                size: metadata.len(),
                modified: metadata.modified().ok(),
            });
        result.push(Fingerprint { name, stamp });
    }
    result.sort_unstable_by(|left, right| compare_names(&left.name, &right.name));
    Ok(result)
}

fn compare_names(left: &str, right: &str) -> Ordering {
    // Match std::filesystem::path::filename ordering in the C++ facade: UTF-16
    // code units on Windows, native UTF-8 bytes on the other supported systems.
    #[cfg(windows)]
    {
        left.encode_utf16().cmp(right.encode_utf16())
    }
    #[cfg(not(windows))]
    {
        left.cmp(right)
    }
}

impl ThemeScanner {
    #[cfg(test)]
    pub(crate) fn test_counts(&self) -> (usize, usize, usize) {
        (
            self.files_read,
            self.runtime.definition_parses,
            self.runtime.css_reads,
        )
    }
    pub(crate) fn plan(
        &mut self,
        settings: &serde_json::Value,
        active: &str,
        colors_revision: u64,
    ) -> Result<serde_json::Value, MError> {
        self.runtime.plan(
            self.root
                .as_deref()
                .ok_or_else(|| MError::invalid_input("theme scanner has no snapshot"))?,
            &self.entries,
            settings,
            active,
            colors_revision,
        )
    }

    pub(crate) fn refresh(&mut self, root: &Path) -> Result<bool, MError> {
        let fingerprints = fingerprint(root)?;
        let same_root = self.root.as_deref() == Some(root);
        if same_root
            && fingerprints.len() == self.entries.len()
            && fingerprints
                .iter()
                .zip(&self.entries)
                .all(|(new, old)| old.can_reuse(new))
        {
            return Ok(false);
        }

        self.revision = self.revision.wrapping_add(1).max(1);
        let mut previous = std::mem::take(&mut self.entries).into_iter().peekable();
        let mut entries = Vec::with_capacity(fingerprints.len());
        for fingerprint in fingerprints {
            while previous
                .peek()
                .is_some_and(|old| compare_names(&old.fingerprint.name, &fingerprint.name).is_lt())
            {
                previous.next();
            }
            let old = if previous
                .peek()
                .is_some_and(|old| old.fingerprint.name == fingerprint.name)
            {
                previous.next()
            } else {
                None
            };
            let unchanged =
                same_root && old.as_ref().is_some_and(|old| old.can_reuse(&fingerprint));
            let (json, revision) = if unchanged {
                let old = old.expect("unchanged theme has a previous entry");
                (old.json, old.revision)
            } else if fingerprint.stamp.is_some() {
                #[cfg(test)]
                {
                    self.files_read += 1;
                }
                (
                    fs::read(root.join(&fingerprint.name).join("skin.json")).ok(),
                    self.revision,
                )
            } else {
                (None, self.revision)
            };
            entries.push(CachedTheme {
                fingerprint,
                json,
                changed: !unchanged,
                revision,
            });
        }

        self.entries = entries;
        self.root = Some(root.to_owned());
        self.view.clear();
        for entry in &self.entries {
            let Some(json) = entry.json.as_ref() else {
                continue;
            };
            self.view.push(MThemeScanEntry {
                native_data: entry.fingerprint.name.as_ptr(),
                native_len: entry.fingerprint.name.len(),
                json_data: json.as_ptr(),
                json_len: json.len(),
                changed: u8::from(entry.changed),
            });
        }
        Ok(true)
    }
}

// IgnoredAny checks JSON syntax without building a Value tree and uses an
// iterative stack for nested objects/arrays. It intentionally ignores Unicode
// surrogate validity and numeric overflow, so validate those scalar cases too.
pub(crate) fn valid_json(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    if serde_json::from_str::<serde::de::IgnoredAny>(text).is_err() {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                let start = index;
                let mut unicode_escape = false;
                index += 1;
                while bytes[index] != b'"' {
                    if bytes[index] == b'\\' {
                        index += 1;
                        unicode_escape |= bytes[index] == b'u';
                    }
                    index += 1;
                }
                index += 1;
                if unicode_escape && serde_json::from_str::<String>(&text[start..index]).is_err() {
                    return false;
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = index;
                index += 1;
                while index < bytes.len()
                    && matches!(bytes[index], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    index += 1;
                }
                if !text[start..index].parse::<f64>().is_ok_and(f64::is_finite) {
                    return false;
                }
            }
            _ => index += 1,
        }
    }
    true
}

unsafe fn path_from_ffi<'a>(data: *const u8, len: usize) -> Result<&'a Path, MError> {
    if data.is_null() || len == 0 {
        return Err(MError::invalid_input("empty theme path"));
    }
    // SAFETY: the caller provides len readable bytes for this call.
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    let text =
        std::str::from_utf8(bytes).map_err(|_| MError::invalid_input("theme path is not UTF-8"))?;
    Ok(Path::new(text))
}

/// Create a scanner. Its calls must be externally serialized.
#[no_mangle]
pub extern "C" fn m_theme_scan_create() -> *mut c_void {
    crate::guard_default(core::ptr::null_mut(), || {
        Box::into_raw(Box::<ThemeScanner>::default()).cast()
    })
}

/// Refresh metadata and incrementally read changed skin.json files.
/// Returns 1 for a changed snapshot, 0 for a cache hit, or a negative error.
/// Cache hits return null/zero outputs and do not read or serialize JSON.
///
/// # Safety
/// handle must be a live scanner, exclusively borrowed for this call.
/// root_data must be readable for root_len bytes. Output pointers must be
/// writable, and err_buf writable for err_cap bytes or null with zero capacity.
/// Returned rows and their bytes are borrowed until the next refresh/destroy.
#[no_mangle]
pub unsafe extern "C" fn m_theme_scan_refresh(
    handle: *mut c_void,
    root_data: *const u8,
    root_len: usize,
    out_entries: *mut *const MThemeScanEntry,
    out_count: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    let mut changed = false;
    let status = unsafe {
        m_ffi::guard_ffi(err_buf, err_cap, || {
            if !out_entries.is_null() {
                *out_entries = core::ptr::null();
            }
            if !out_count.is_null() {
                *out_count = 0;
            }
            if handle.is_null() || out_entries.is_null() || out_count.is_null() {
                return Err(MError::invalid_input("invalid theme scanner or outputs"));
            }
            let root = path_from_ffi(root_data, root_len)?;
            let scanner = &mut *handle.cast::<ThemeScanner>();
            changed = scanner.refresh(root)?;
            if changed {
                *out_entries = scanner.view.as_ptr();
                *out_count = scanner.view.len();
            }
            Ok(())
        })
    };
    if status == M_OK && changed {
        1
    } else {
        status
    }
}

/// Read and validate a skin.json file without constructing a JSON object tree.
///
/// # Safety
/// path_data must be readable for path_len bytes until this call returns.
#[no_mangle]
pub unsafe extern "C" fn m_theme_file_is_valid(path_data: *const u8, path_len: usize) -> u8 {
    crate::guard_default(0, || {
        let Ok(path) = (unsafe { path_from_ffi(path_data, path_len) }) else {
            return 0;
        };
        u8::from(
            fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
                && fs::read(path).is_ok_and(|bytes| valid_json(&bytes)),
        )
    })
}

/// Release a scanner and invalidate all its borrowed rows.
///
/// # Safety
/// handle must be null or a live scanner with no concurrent calls/readers.
#[no_mangle]
pub unsafe extern "C" fn m_theme_scan_destroy(handle: *mut c_void) {
    crate::guard_default((), || {
        if !handle.is_null() {
            // SAFETY: the handle came from Box::into_raw in create.
            drop(unsafe { Box::from_raw(handle.cast::<ThemeScanner>()) });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "millennium-theme-scan-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, data: &[u8]) {
            let theme = self.0.join(name);
            fs::create_dir_all(&theme).unwrap();
            fs::write(theme.join("skin.json"), data).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn unchanged_scans_do_not_reread_and_changes_only_read_affected_files() {
        let fixture = Fixture::new();
        fixture.write("zeta", br#"{"second":2,"first":1}"#);
        fixture.write("alpha", br#"{"name":"alpha"}"#);
        fixture.write("主题", br#"{"name":"unicode"}"#);
        fs::create_dir_all(fixture.0.join("missing")).unwrap();
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 3);
        assert_eq!(scanner.view.len(), 3);
        assert_eq!(scanner.entries[0].fingerprint.name, "alpha");
        assert_eq!(scanner.entries[3].fingerprint.name, "主题");
        assert_eq!(
            scanner.entries[2].json.as_deref(),
            Some(br#"{"second":2,"first":1}"#.as_slice())
        );
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 3);

        fixture.write("alpha", br#"{"name":"updated alpha"}"#);
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 4);
        assert_eq!(scanner.view[0].changed, 1);
        assert_eq!(scanner.view[1].changed, 0);
        assert_eq!(scanner.view[2].changed, 0);

        fs::remove_dir_all(fixture.0.join("zeta")).unwrap();
        fixture.write("missing", b"{}");
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 5);
        assert_eq!(scanner.view.len(), 3);
        assert!(!scanner.refresh(&fixture.0).unwrap());
    }

    #[test]
    fn changing_roots_never_reuses_another_roots_json() {
        let first = Fixture::new();
        let second = Fixture::new();
        first.write("theme", br#"{"a":1}"#);
        second.write("theme", br#"{"b":2}"#);
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&first.0).unwrap());
        assert!(scanner.refresh(&second.0).unwrap());
        assert_eq!(scanner.files_read, 2);
        assert_eq!(scanner.view[0].changed, 1);
        assert_eq!(
            scanner.entries[0].json.as_deref(),
            Some(br#"{"b":2}"#.as_slice())
        );
    }

    #[test]
    fn unreadable_files_are_retried_without_metadata_changes() {
        let fixture = Fixture::new();
        fixture.write("alpha", br#"{"name":"alpha"}"#);
        fixture.write("zeta", br#"{"name":"zeta"}"#);
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 2);

        // Model metadata success followed by a transient read failure without
        // relying on filesystem permission behavior on the test platform.
        assert!(scanner.entries[0].fingerprint.stamp.is_some());
        scanner.entries[0].json = None;
        scanner.view.clear();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 3);
        assert_eq!(scanner.view.len(), 2);
        assert_eq!(scanner.view[0].changed, 1);
        assert_eq!(scanner.view[1].changed, 0);
        assert_eq!(
            scanner.entries[0].json.as_deref(),
            Some(br#"{"name":"alpha"}"#.as_slice())
        );
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 3);

        // A separate changed theme already defeats the overall cache hit;
        // failed reads must also bypass the per-entry reuse branch.
        scanner.entries[0].json = None;
        scanner.view.clear();
        fixture.write("zeta", br#"{"name":"updated zeta"}"#);
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 5);
        assert_eq!(scanner.view.len(), 2);
        assert_eq!(scanner.view[0].changed, 1);
        assert_eq!(scanner.view[1].changed, 1);
        assert!(scanner.entries[0].json.is_some());
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 5);
    }

    #[test]
    fn supplementary_names_follow_native_order_during_incremental_merges() {
        let fixture = Fixture::new();
        let bmp = "\u{e000}";
        let supplementary = "\u{1f600}";
        fixture.write(bmp, b"{}");
        fixture.write(supplementary, b"{}");
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        #[cfg(windows)]
        let expected = [supplementary, bmp];
        #[cfg(not(windows))]
        let expected = [bmp, supplementary];
        assert_eq!(
            scanner
                .entries
                .iter()
                .map(|entry| entry.fingerprint.name.as_str())
                .collect::<Vec<_>>(),
            expected
        );

        fixture.write(expected[0], b"{\"changed\":true}");
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 3);
        assert_eq!(scanner.view[0].changed, 1);
        assert_eq!(scanner.view[1].changed, 0);
        fs::remove_dir_all(fixture.0.join(expected[0])).unwrap();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.entries[0].fingerprint.name, expected[1]);
        assert_eq!(scanner.view[0].changed, 0);
        assert_eq!(scanner.files_read, 3);
    }

    #[test]
    fn failing_root_refresh_preserves_the_previous_snapshot() {
        let fixture = Fixture::new();
        fixture.write("theme", b"{}");
        let invalid_root = fixture.0.join("not-a-directory");
        fs::write(&invalid_root, b"file").unwrap();
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert!(scanner.refresh(&invalid_root).is_err());
        assert_eq!(scanner.root.as_deref(), Some(fixture.0.as_path()));
        assert_eq!(scanner.entries.len(), 1);
        assert_eq!(scanner.entries[0].json.as_deref(), Some(b"{}".as_slice()));
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.files_read, 1);
    }

    #[test]
    fn validation_checks_scalars_unicode_and_bom_without_limiting_depth() {
        for json in [
            br#"{"b":1,"a":[true,null,-2.5e3]}"#.as_slice(),
            b"\xef\xbb\xbf{}",
            br#""\ud83d\ude00""#,
            br#""\\ud800""#,
            b"1e-99999",
        ] {
            assert!(valid_json(json), "{json:?}");
        }
        for json in [
            b"{} true".as_slice(),
            b"{broken}",
            b"[1,]",
            b"1e99999",
            br#""\ud800""#,
            br#""\udc00""#,
            b"\"\xff\"",
        ] {
            assert!(!valid_json(json), "{json:?}");
        }
        let deep = format!("{}0{}", "[".repeat(1000), "]".repeat(1000));
        assert!(valid_json(deep.as_bytes()));
    }

    #[test]
    fn ffi_handles_invalid_inputs_without_unwinding() {
        let mut rows = core::ptr::dangling::<MThemeScanEntry>();
        let mut count = 123;
        assert!(
            unsafe {
                m_theme_scan_refresh(
                    core::ptr::null_mut(),
                    b"root".as_ptr(),
                    4,
                    &mut rows,
                    &mut count,
                    core::ptr::null_mut(),
                    0,
                )
            } < 0
        );
        assert!(rows.is_null());
        assert_eq!(count, 0);
        assert_eq!(unsafe { m_theme_file_is_valid(core::ptr::null(), 0) }, 0);
        unsafe { m_theme_scan_destroy(core::ptr::null_mut()) };
    }
}
