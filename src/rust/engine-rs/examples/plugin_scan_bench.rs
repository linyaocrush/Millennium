//! Offline scanner-only benchmark: cargo run -p engine-rs --release --example plugin_scan_bench
//! Baseline deliberately rereads/parses all plugins; it is not Steam startup time.

use engine_rs::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const SAMPLES: usize = 31;

struct Fixture(PathBuf);
impl Fixture {
    fn new(count: usize) -> Self {
        let root = std::env::temp_dir().join(format!(
            "millennium-plugin-benchmark-{}-{count}",
            std::process::id()
        ));
        assert!(!root.exists(), "benchmark fixture already exists");
        fs::create_dir_all(&root).unwrap();
        let result = Self(root);
        for index in 0..count {
            if index % 2 == 0 {
                result.write_loose(index, "1");
            } else {
                fs::write(
                    result.0.join(format!("plugin-{index}.star")),
                    star_bytes(&format!("plugin-{index}")),
                )
                .unwrap();
            }
        }
        result
    }
    fn write_loose(&self, index: usize, version: &str) {
        let directory = self.0.join(format!("plugin-{index}"));
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("plugin.json"), serde_json::to_vec(&serde_json::json!({ "name": format!("plugin-{index}"), "version": version, "description": "x".repeat(1024) })).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn star_bytes(id: &str) -> Vec<u8> {
    fn text(out: &mut Vec<u8>, text: &str) {
        assert!(text.len() < 32);
        out.push(0xa0 | text.len() as u8);
        out.extend_from_slice(text.as_bytes());
    }
    let mut metadata = vec![0x83];
    for (key, value) in [("id", id), ("name", id), ("entry", "main.lua")] {
        text(&mut metadata, key);
        text(&mut metadata, value);
    }
    let start = 12 + 2 * 256;
    let mut bytes = vec![0; start];
    bytes[..4].copy_from_slice(b"STAR");
    bytes[4] = 2;
    bytes[6] = 2;
    bytes[12] = 1;
    bytes[20..28].copy_from_slice(&(start as u64).to_le_bytes());
    bytes[28..36].copy_from_slice(&(metadata.len() as u64).to_le_bytes());
    bytes[268] = 2;
    bytes[276..284].copy_from_slice(&((start + metadata.len()) as u64).to_le_bytes());
    bytes.extend(metadata);
    bytes
}

struct Scanner(*mut core::ffi::c_void);
impl Scanner {
    fn new() -> Self {
        let handle = m_plugin_scan_create();
        assert!(!handle.is_null());
        Self(handle)
    }
    fn refresh(&self, root: &Path) -> bool {
        let root = root.to_str().unwrap();
        let mut rows = core::ptr::null();
        let mut count = 0;
        let mut error = [0i8; 512];
        let status = unsafe {
            m_plugin_scan_refresh(
                self.0,
                root.as_ptr(),
                root.len(),
                &mut rows,
                &mut count,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        assert!(status >= 0);
        if status == 1 {
            for row in unsafe { std::slice::from_raw_parts(rows, count) } {
                assert_eq!(row.error_len, 0);
            }
        }
        status == 1
    }
    fn stats(&self) -> MPluginScanStats {
        let mut stats = MPluginScanStats::default();
        assert_eq!(unsafe { m_plugin_scan_stats(self.0, &mut stats) }, 1);
        stats
    }
}
impl Drop for Scanner {
    fn drop(&mut self) {
        unsafe {
            m_plugin_scan_destroy(self.0);
        }
    }
}

fn baseline_full_parse(root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let _: serde_json::Value =
                serde_json::from_slice(&fs::read(path.join("plugin.json")).unwrap()).unwrap();
        } else {
            std::hint::black_box(star_codec::parse_plugin(&path).unwrap());
        }
    }
}

fn report(label: &str, mut values: Vec<u128>) {
    values.sort_unstable();
    println!(
        "{label}: median_us={:.3} p95_us={:.3} samples={}",
        values[values.len() / 2] as f64 / 1000.0,
        values[(values.len() * 95).div_ceil(100) - 1] as f64 / 1000.0,
        values.len()
    );
}

fn main() {
    println!("layer=Rust plugin discovery; 50% loose, 50% unsigned STAR; baseline=full read/parse reference; warm OS cache; no Steam");
    for count in [10, 100, 1000] {
        let fixture = Fixture::new(count);
        let mut baseline = Vec::new();
        let mut cold = Vec::new();
        for _ in 0..SAMPLES {
            let start = Instant::now();
            baseline_full_parse(&fixture.0);
            baseline.push(start.elapsed().as_nanos());
            let scanner = Scanner::new();
            let start = Instant::now();
            assert!(scanner.refresh(&fixture.0));
            cold.push(start.elapsed().as_nanos());
        }
        let scanner = Scanner::new();
        scanner.refresh(&fixture.0);
        let before = scanner.stats();
        let mut warm = Vec::new();
        let mut reused = 0;
        for _ in 0..SAMPLES {
            let start = Instant::now();
            reused += usize::from(!scanner.refresh(&fixture.0));
            warm.push(start.elapsed().as_nanos());
        }
        let after = scanner.stats();
        println!("plugins={count}");
        report("baseline_full_parse", baseline);
        report("scanner_cold", cold);
        report("scanner_warm", warm);
        println!(
            "warm_snapshot_reuse={reused}/{SAMPLES} files_read={} star_parses={}",
            after.files_read - before.files_read,
            after.star_parses - before.star_parses
        );
        let mut changed = Vec::new();
        for sample in 0..SAMPLES {
            fixture.write_loose(0, &"v".repeat(sample + 2));
            let start = Instant::now();
            assert!(scanner.refresh(&fixture.0));
            changed.push(start.elapsed().as_nanos());
        }
        report("one_loose_change", changed);
        let changed = scanner.stats();
        println!(
            "changed_files_read={} changed_star_parses={}",
            changed.files_read - after.files_read,
            changed.star_parses - after.star_parses
        );
        assert_eq!(after.files_read, count as u64);
        assert_eq!(changed.files_read - after.files_read, SAMPLES as u64);
        assert_eq!(changed.star_parses, count as u64 / 2);
    }
}
