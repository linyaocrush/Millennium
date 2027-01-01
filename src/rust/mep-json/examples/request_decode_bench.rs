//! Run with cargo run -p mep-json --example request_decode_bench --release.
//! Compares the owned compatibility API with the server's borrowed wire API.

use mep_json::{decode_request_msgpack, decode_request_msgpack_view};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    println!("params_bytes,iterations,owned_ms,borrowed_ms");
    for size in [0usize, 1024, 64 * 1024, 1024 * 1024] {
        // {"id":"1", "method":"m", "params": <bin32 payload>}
        let mut payload = vec![
            0x83, 0xA2, b'i', b'd', 0xA1, b'1', 0xA6, b'm', b'e', b't', b'h', b'o', b'd', 0xA1,
            b'm', 0xA6, b'p', b'a', b'r', b'a', b'm', b's', 0xC6,
        ];
        payload.extend_from_slice(&(size as u32).to_be_bytes());
        payload.resize(payload.len() + size, b'x');
        let iterations = (256 * 1024 * 1024 / (size + 128)).clamp(1000, 500_000);
        for _ in 0..100 {
            black_box(decode_request_msgpack(black_box(&payload)).unwrap());
            black_box(decode_request_msgpack_view(black_box(&payload)).unwrap());
        }
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(decode_request_msgpack(black_box(&payload)).unwrap());
        }
        let owned = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(decode_request_msgpack_view(black_box(&payload)).unwrap());
        }
        let borrowed = started.elapsed().as_secs_f64() * 1000.0;
        println!("{size},{iterations},{owned:.3},{borrowed:.3}");
    }
}
