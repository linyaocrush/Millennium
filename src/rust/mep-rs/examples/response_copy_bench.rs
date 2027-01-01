//! Run with: cargo run --release --offline --locked -p mep-rs --example response_copy_bench
//! Measures identical envelope encoding plus the two former response copies.
//! Does not include C++ result encoding, sockets, locks, dispatch or Steam.

use std::hint::black_box;
use std::time::{Duration, Instant};

const ROUNDS: usize = 21;
const RESPONSES: usize = 32;

fn consume(bytes: &[u8]) -> usize {
    black_box(bytes);
    bytes.len() ^ usize::from(bytes[0]) ^ usize::from(bytes[bytes.len() - 1])
}

fn encode_and_emit(result: &[u8], copies: bool) -> (usize, usize) {
    let mut checksum = 0usize;
    let mut copied_bytes = 0;
    for _ in 0..RESPONSES {
        let encoded =
            mep_json::encode_response_msgpack(b"bench", black_box(result), b"", false).unwrap();
        if copies {
            // Former Rust encoder -> C++ response vector -> Rust worker vector.
            let cpp_response = black_box(encoded.as_slice()).to_vec();
            let rust_response = black_box(cpp_response.as_slice()).to_vec();
            copied_bytes += 2 * encoded.len();
            checksum = checksum.wrapping_add(consume(&rust_response));
        } else {
            // Synchronous send borrows the encoded buffer until completion.
            checksum = checksum.wrapping_add(consume(&encoded));
        }
    }
    (checksum, copied_bytes)
}

fn samples(mut task: impl FnMut() -> (usize, usize)) -> ((usize, usize), Duration, Duration) {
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

fn main() {
    println!("MEP response-copy microbench; {ROUNDS} timed passes after one warmup, {RESPONSES} responses/pass.");
    println!(
        "P95 is over whole passes, normalized per response; encoder input/output is identical."
    );
    for length in [64 * 1024, 1024 * 1024] {
        let mut result = Vec::with_capacity(length + 5);
        result.push(0xDB); // str32
        result.extend_from_slice(&(length as u32).to_be_bytes());
        result.resize(length + 5, b'r');
        assert_eq!(
            encode_and_emit(&result, true).0,
            encode_and_emit(&result, false).0
        );
        for copies in [true, false] {
            let ((checksum, moved), median, p95) =
                samples(|| encode_and_emit(black_box(&result), copies));
            println!(
                "result_bytes={length} path={} median_us_per_response={:.3} p95_us_per_response={:.3} additional_copy_bytes_per_pass={moved} additional_payload_allocations_per_pass={} checksum={checksum}",
                if copies { "two_copies" } else { "direct_borrow" },
                median.as_secs_f64() * 1_000_000.0 / RESPONSES as f64,
                p95.as_secs_f64() * 1_000_000.0 / RESPONSES as f64,
                if copies { 2 * RESPONSES } else { 0 },
            );
        }
    }
}
