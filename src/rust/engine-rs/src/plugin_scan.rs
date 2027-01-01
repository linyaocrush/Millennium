//! Incremental discovery of loose and STAR plugins. The host parses loose JSON
//! to retain its existing validation rules. Rows borrow scanner-owned storage.

use core::ffi::{c_char, c_void};
use m_ffi::{guard_ffi, MError};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[repr(C)]
pub struct MPluginScanEntry {
    pub native_data: *const u8,
    pub native_len: usize,
    pub json_data: *const u8,
    pub json_len: usize,
    pub error_data: *const u8,
    pub error_len: usize,
    /// Zero for loose plugin.json bytes, one for normalized STAR metadata JSON.
    pub format: u32,
    pub changed: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MPluginScanStats {
    pub refreshes: u64,
    pub files_read: u64,
    pub star_parses: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
}

struct Candidate {
    name: String,
    format: u32,
    stamp: Option<Stamp>,
    error: String,
}

struct CachedPlugin {
    candidate: Candidate,
    json: Option<Vec<u8>>,
    error: String,
    changed: bool,
    retry: bool,
}

impl CachedPlugin {
    fn reusable(&self, new: &Candidate) -> bool {
        self.candidate.name == new.name
            && self.candidate.format == new.format
            && self.candidate.stamp == new.stamp
            && new.stamp.as_ref().is_some_and(|stamp| stamp.modified.is_some())
            && new.error.is_empty()
            // Do not pin a temporary sharing violation or read failure as absence.
            && !self.retry
    }
}

#[derive(Default)]
struct PluginScanner {
    root: Option<PathBuf>,
    entries: Vec<CachedPlugin>,
    view: Vec<MPluginScanEntry>,
    stats: MPluginScanStats,
}

fn candidates(root: &Path) -> Result<Vec<Candidate>, MError> {
    fs::create_dir_all(root).map_err(|error| MError::io(error.to_string()))?;
    let mut result = Vec::new();
    for entry in fs::read_dir(root).map_err(|error| MError::io(error.to_string()))? {
        let entry = entry.map_err(|error| MError::io(error.to_string()))?;
        let kind = entry
            .file_type()
            .map_err(|error| MError::io(error.to_string()))?;
        let path = entry.path();
        // C++ directory_entry follows symlinks when testing file/directory kinds.
        let linked = if kind.is_symlink() {
            fs::metadata(&path).ok()
        } else {
            None
        };
        let directory = kind.is_dir() || linked.as_ref().is_some_and(fs::Metadata::is_dir);
        let regular = kind.is_file() || linked.as_ref().is_some_and(fs::Metadata::is_file);
        let format = if directory {
            0
        } else if regular
            && path
                .extension()
                .is_some_and(|extension| extension == "star")
        {
            1
        } else {
            continue;
        };
        // Native names cross the JSON/UTF-8 host boundary. An unrepresentable
        // entry must not block discovery of unrelated plugins in this root.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let metadata = fs::metadata(if format == 0 {
            path.join("plugin.json")
        } else {
            path
        });
        let (stamp, error) = match metadata {
            Ok(metadata) => (
                Some(Stamp {
                    size: metadata.len(),
                    modified: metadata.modified().ok(),
                }),
                String::new(),
            ),
            Err(error) if format == 0 && error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => (None, error.to_string()),
        };
        result.push(Candidate {
            name,
            format,
            stamp,
            error,
        });
    }
    // Preserve native enumeration order. Duplicate plugin IDs and unconstrained
    // dependency ordering use the first discovered occurrence.
    Ok(result)
}

impl PluginScanner {
    fn refresh(&mut self, root: &Path) -> Result<bool, MError> {
        self.stats.refreshes += 1;
        // Complete enumeration before mutating the previous successful snapshot.
        let candidates = candidates(root)?;
        let same_root = self.root.as_deref() == Some(root);
        if same_root
            && candidates.len() == self.entries.len()
            && candidates
                .iter()
                .zip(&self.entries)
                .all(|(candidate, old)| old.reusable(candidate))
        {
            return Ok(false);
        }
        let mut previous: HashMap<_, _> = std::mem::take(&mut self.entries)
            .into_iter()
            .map(|entry| (entry.candidate.name.clone(), entry))
            .collect();
        let mut entries = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            if same_root {
                if let Some(mut old) = previous
                    .remove(&candidate.name)
                    .filter(|old| old.reusable(&candidate))
                {
                    old.changed = false;
                    entries.push(old);
                    continue;
                }
            }
            let path = root.join(&candidate.name);
            let read = if !candidate.error.is_empty() {
                Err(MError::io(candidate.error.clone()))
            } else {
                self.stats.files_read += 1;
                if candidate.format == 0 {
                    fs::read(path.join("plugin.json"))
                        .map_err(|error| MError::io(error.to_string()))
                } else {
                    self.stats.star_parses += 1;
                    star_codec::parse_plugin(&path).and_then(|metadata| {
                        serde_json::to_vec(&metadata)
                            .map_err(|error| MError::internal(error.to_string()))
                    })
                }
            };
            let (json, error, retry) = match read {
                Ok(json) => (Some(json), String::new(), false),
                Err(error) => (
                    None,
                    error.message,
                    error.code != m_ffi::M_ERR_INVALID_INPUT,
                ),
            };
            entries.push(CachedPlugin {
                candidate,
                json,
                error,
                changed: true,
                retry,
            });
        }
        self.entries = entries;
        self.root = Some(root.to_owned());
        self.view.clear();
        self.view.extend(self.entries.iter().map(|entry| {
            MPluginScanEntry {
                native_data: entry.candidate.name.as_ptr(),
                native_len: entry.candidate.name.len(),
                json_data: entry
                    .json
                    .as_ref()
                    .map_or(core::ptr::null(), |json| json.as_ptr()),
                json_len: entry.json.as_ref().map_or(0, Vec::len),
                error_data: entry.error.as_ptr(),
                error_len: entry.error.len(),
                format: entry.candidate.format,
                changed: u8::from(entry.changed),
            }
        }));
        Ok(true)
    }
}

/// Create a plugin scanner. Its calls must be externally serialized.
#[no_mangle]
pub extern "C" fn m_plugin_scan_create() -> *mut c_void {
    crate::guard_default(core::ptr::null_mut(), || {
        Box::into_raw(Box::<PluginScanner>::default()).cast()
    })
}

/// Refresh plugin discovery. Returns 1 for changed data, 0 for a cache hit or a
/// negative error. Cache hits return null/zero output without reading metadata
/// files. Errors retain the previous scanner snapshot and are retried.
///
/// # Safety
/// handle must be a live, exclusively borrowed scanner. root_data is readable
/// UTF-8 for root_len bytes. Outputs must be writable. Rows and all their bytes
/// remain borrowed until the next refresh/destroy; copy them under the same lock.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_scan_refresh(
    handle: *mut c_void,
    root_data: *const u8,
    root_len: usize,
    out_rows: *mut *const MPluginScanEntry,
    out_count: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    let mut changed = false;
    let status = unsafe {
        guard_ffi(err_buf, err_cap, || {
            if !out_rows.is_null() {
                *out_rows = core::ptr::null();
            }
            if !out_count.is_null() {
                *out_count = 0;
            }
            if out_rows.is_null() || out_count.is_null() {
                return Err(MError::invalid_input("null plugin scan output"));
            }
            if handle.is_null() || root_data.is_null() || root_len == 0 {
                return Err(MError::invalid_input("empty plugin scan handle/path"));
            }
            let bytes = core::slice::from_raw_parts(root_data, root_len);
            let root = std::str::from_utf8(bytes)
                .map_err(|_| MError::invalid_input("plugin path is not UTF-8"))?;
            let scanner = &mut *handle.cast::<PluginScanner>();
            changed = scanner.refresh(Path::new(root))?;
            if changed {
                *out_rows = scanner.view.as_ptr();
                *out_count = scanner.view.len();
            }
            Ok(())
        })
    };
    if status == 0 {
        i32::from(changed)
    } else {
        status
    }
}

/// Read cumulative discovery work counters without resetting the scanner.
///
/// # Safety
/// handle must be live and externally serialized; out_stats must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_scan_stats(
    handle: *const c_void,
    out_stats: *mut MPluginScanStats,
) -> u8 {
    if !out_stats.is_null() {
        unsafe {
            *out_stats = MPluginScanStats::default();
        }
    }
    if handle.is_null() || out_stats.is_null() {
        return 0;
    }
    unsafe {
        *out_stats = (*handle.cast::<PluginScanner>()).stats;
    }
    1
}

/// Destroy a scanner, invalidating all borrowed rows. Null is allowed.
///
/// # Safety
/// handle is null or an unfreed scanner with no concurrent users.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_scan_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle.cast::<PluginScanner>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "millennium-plugin-scan-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
        fn write(&self, name: &str, json: &[u8]) {
            fs::create_dir_all(self.0.join(name)).unwrap();
            fs::write(self.0.join(name).join("plugin.json"), json).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn incremental_reads_reuse_unchanged_entries_and_preserve_bytes() {
        let fixture = Fixture::new();
        fixture.write("中文😀", br#"{ "name": "alpha", "z": 1, "a": 2 }"#);
        fixture.write("beta", br#"{"name":"beta"}"#);
        let mut scanner = PluginScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 2);
        let pointer = scanner
            .entries
            .iter()
            .find(|entry| entry.candidate.name == "中文😀")
            .unwrap()
            .json
            .as_ref()
            .unwrap()
            .as_ptr();
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 2);
        fixture.write("beta", br#"{"name":"beta", "version":"2.0.0"}"#);
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 3);
        let alpha = scanner
            .entries
            .iter()
            .find(|entry| entry.candidate.name == "中文😀")
            .unwrap();
        assert!(!alpha.changed);
        assert_eq!(alpha.json.as_ref().unwrap().as_ptr(), pointer);
        assert_eq!(
            alpha.json.as_ref().unwrap(),
            br#"{ "name": "alpha", "z": 1, "a": 2 }"#
        );
        fs::remove_dir_all(fixture.0.join("beta")).unwrap();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.entries.len(), 1);
        assert_eq!(scanner.stats.files_read, 3);
    }

    #[test]
    fn failed_reads_retry_and_root_errors_keep_the_previous_snapshot() {
        let fixture = Fixture::new();
        fixture.write("alpha", br#"{"name":"alpha"}"#);
        let mut scanner = PluginScanner::default();
        scanner.refresh(&fixture.0).unwrap();
        // Simulate an I/O failure after metadata succeeded, without changing stamp.
        scanner.entries[0].json = None;
        scanner.entries[0].retry = true;
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 2);
        assert!(scanner.entries[0].json.is_some());
        let file = fixture.0.join("not-a-directory");
        fs::write(&file, b"x").unwrap();
        assert!(scanner.refresh(&file).is_err());
        assert_eq!(scanner.entries.len(), 1);
        assert!(!scanner.refresh(&fixture.0).unwrap());
        let second = Fixture::new();
        second.write("alpha", br#"{"name":"different-root"}"#);
        assert!(scanner.refresh(&second.0).unwrap());
        assert!(scanner.entries[0].changed);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_entries_do_not_block_valid_plugins() {
        use std::os::unix::ffi::OsStringExt;

        let fixture = Fixture::new();
        fixture.write("alpha", br#"{"name":"alpha"}"#);
        let unrelated = fixture
            .0
            .join(std::ffi::OsString::from_vec(b"\xff-unrelated".to_vec()));
        fs::create_dir(&unrelated).unwrap();
        let loose = fixture
            .0
            .join(std::ffi::OsString::from_vec(b"\xff-plugin".to_vec()));
        fs::create_dir(&loose).unwrap();
        fs::write(loose.join("plugin.json"), br#"{"name":"ignored"}"#).unwrap();
        let star = fixture
            .0
            .join(std::ffi::OsString::from_vec(b"\xff.star".to_vec()));
        fs::write(star, b"invalid STAR").unwrap();

        let mut scanner = PluginScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.entries.len(), 1);
        assert_eq!(scanner.entries[0].candidate.name, "alpha");
        assert_eq!(scanner.stats.files_read, 1);
        assert_eq!(scanner.stats.star_parses, 0);
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 1);
        fixture.write("alpha", br#"{"name":"alpha","version":"2"}"#);
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.entries.len(), 1);
        assert_eq!(scanner.stats.files_read, 2);
    }

    #[test]
    fn invalid_star_is_negative_cached_until_its_stamp_changes() {
        let fixture = Fixture::new();
        fs::write(fixture.0.join("broken.star"), b"invalid STAR").unwrap();
        let mut scanner = PluginScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert!(scanner.entries[0].json.is_none());
        assert!(!scanner.entries[0].retry);
        assert_eq!(scanner.stats.star_parses, 1);
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.star_parses, 1);
        fs::write(fixture.0.join("broken.star"), b"a different invalid STAR").unwrap();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.star_parses, 2);
    }

    #[test]
    fn native_order_changes_publish_without_rereading_unchanged_files() {
        let fixture = Fixture::new();
        fixture.write("alpha", br#"{"name":"duplicate"}"#);
        fixture.write("beta", br#"{"name":"duplicate"}"#);
        let mut scanner = PluginScanner::default();
        scanner.refresh(&fixture.0).unwrap();
        let native_order: Vec<_> = scanner
            .entries
            .iter()
            .map(|entry| entry.candidate.name.clone())
            .collect();
        scanner.entries.reverse();
        assert!(scanner.refresh(&fixture.0).unwrap());
        assert_eq!(scanner.stats.files_read, 2);
        assert_eq!(
            scanner
                .entries
                .iter()
                .map(|entry| entry.candidate.name.clone())
                .collect::<Vec<_>>(),
            native_order
        );
        assert!(scanner.entries.iter().all(|entry| !entry.changed));
    }

    #[test]
    fn ffi_initializes_outputs_and_rejects_invalid_arguments() {
        let mut rows = core::ptr::dangling::<MPluginScanEntry>();
        let mut count = 123;
        assert!(
            unsafe {
                m_plugin_scan_refresh(
                    core::ptr::null_mut(),
                    core::ptr::null(),
                    0,
                    &mut rows,
                    &mut count,
                    core::ptr::null_mut(),
                    0,
                )
            } < 0
        );
        assert!(rows.is_null());
        assert_eq!(count, 0);
        count = 123;
        assert!(
            unsafe {
                m_plugin_scan_refresh(
                    core::ptr::null_mut(),
                    core::ptr::null(),
                    0,
                    core::ptr::null_mut(),
                    &mut count,
                    core::ptr::null_mut(),
                    0,
                )
            } < 0
        );
        assert_eq!(count, 0);
        let mut stats = MPluginScanStats {
            refreshes: 42,
            files_read: 42,
            star_parses: 42,
        };
        assert_eq!(
            unsafe { m_plugin_scan_stats(core::ptr::null(), &mut stats) },
            0
        );
        assert_eq!(stats.refreshes, 0);
        unsafe {
            m_plugin_scan_destroy(core::ptr::null_mut());
        }
    }
}
