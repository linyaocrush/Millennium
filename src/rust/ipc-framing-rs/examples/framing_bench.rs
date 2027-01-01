//! Run with: cargo run --release --offline --locked -p ipc-framing-rs
//! --example framing_bench --features bench-metrics
//! Compares framing/storage work only; it does not measure sockets or Steam.

use ipc_framing_rs::{FrameBuffer, NulFramer};
use std::hint::black_box;
use std::time::{Duration, Instant};

const ROUNDS: usize = 21;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Work {
    checksum: usize,
    frames: usize,
    inspected: usize,
    moved: usize,
    growths: usize,
}

fn observe(bytes: &[u8], work: &mut Work) {
    black_box(bytes);
    work.checksum = work
        .checksum
        .wrapping_add(bytes.len() ^ usize::from(bytes[0]) ^ usize::from(bytes[bytes.len() - 1]));
    work.frames += 1;
}

fn legacy_nul(input: &[u8], chunk_size: usize) -> Work {
    let mut bytes = Vec::new();
    let mut work = Work::default();
    for chunk in input.chunks(chunk_size) {
        let capacity = bytes.capacity();
        bytes.extend_from_slice(chunk);
        work.growths += usize::from(bytes.capacity() != capacity);
        loop {
            let delimiter = bytes.iter().position(|&byte| byte == 0);
            work.inspected += delimiter.map_or(bytes.len(), |offset| offset + 1);
            let Some(end) = delimiter else { break };
            if end != 0 {
                observe(&bytes[..end], &mut work);
            }
            work.moved += bytes.len() - end - 1;
            bytes.drain(..=end);
        }
    }
    work
}

fn incremental_nul(input: &[u8], chunk_size: usize) -> Work {
    let mut framer = NulFramer::default();
    let mut work = Work::default();
    for chunk in input.chunks(chunk_size) {
        framer.push(chunk).unwrap();
        while let Some(frame) = framer.next_frame() {
            observe(frame, &mut work);
        }
    }
    (work.inspected, work.moved, work.growths) = framer.work_counts();
    work
}

fn receive_storage(payloads: &[Vec<u8>], reuse: bool) -> Work {
    let mut buffer = FrameBuffer::new(16 * 1024 * 1024).unwrap();
    let mut work = Work::default();
    for _ in 0..64 {
        for payload in payloads {
            if reuse {
                let bytes = buffer
                    .prepare((payload.len() as u32).to_le_bytes())
                    .unwrap();
                bytes.copy_from_slice(black_box(payload));
                observe(bytes, &mut work);
            } else {
                let mut bytes = vec![0; payload.len()];
                work.growths += 1;
                bytes.copy_from_slice(black_box(payload));
                observe(&bytes, &mut work);
            }
            work.moved += payload.len();
        }
    }
    if reuse {
        work.growths = buffer.capacity_growths();
    }
    work
}

fn samples(mut task: impl FnMut() -> Work) -> (Work, Duration, Duration) {
    let expected = task();
    let mut elapsed = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let start = Instant::now();
        let result = black_box(task());
        elapsed.push(start.elapsed());
        assert_eq!(result, expected);
    }
    elapsed.sort_unstable();
    (
        expected,
        elapsed[ROUNDS / 2],
        elapsed[(ROUNDS * 95).div_ceil(100) - 1],
    )
}

fn print_result(label: &str, result: (Work, Duration, Duration)) {
    let (work, median, p95) = result;
    println!(
        "{label}: median_ms={:.3} p95_ms={:.3} frames={} inspected_bytes={} moved_bytes={} capacity_growths={} checksum={}",
        median.as_secs_f64() * 1000.0,
        p95.as_secs_f64() * 1000.0,
        work.frames,
        work.inspected,
        work.moved,
        work.growths,
        work.checksum,
    );
}

fn main() {
    println!(
        "IPC framing microbench; {ROUNDS} timed passes after one warmup; P95 is over whole passes."
    );
    println!("NUL counters include delimiter scans and explicit suffix moves; buffer growth may also move allocation contents.");
    let mut short = Vec::new();
    for index in 0..20_000 {
        short.extend(std::iter::repeat_n(b'a' + (index % 26) as u8, 63));
        short.push(0);
    }
    let mut large = vec![b'x'; 1024 * 1024];
    large.push(0);
    for (name, input, chunk) in [
        ("short_frames", &short, 4096),
        ("fragmented_1MiB", &large, 4096),
    ] {
        let before = legacy_nul(input, chunk);
        let after = incremental_nul(input, chunk);
        assert_eq!(
            (before.frames, before.checksum),
            (after.frames, after.checksum)
        );
        print_result(
            &format!("{name}/restart_scan_front_erase"),
            samples(|| legacy_nul(black_box(input), chunk)),
        );
        print_result(
            &format!("{name}/incremental_rust"),
            samples(|| incremental_nul(black_box(input), chunk)),
        );
    }
    let payloads: Vec<Vec<u8>> = [4096, 16_384, 131_072, 32_768]
        .into_iter()
        .map(|length| vec![b'p'; length])
        .collect();
    let before = receive_storage(&payloads, false);
    let after = receive_storage(&payloads, true);
    assert_eq!(
        (before.frames, before.checksum, before.moved),
        (after.frames, after.checksum, after.moved)
    );
    print_result(
        "rpc/fresh_vec",
        samples(|| receive_storage(black_box(&payloads), false)),
    );
    print_result(
        "rpc/reused_rust_buffer",
        samples(|| receive_storage(black_box(&payloads), true)),
    );
    println!("RPC copies simulate recv writes, excluding socket and MessagePack parsing costs. Normal builds omit work counters.");
}
