//! Stateful byte framing shared by the parent and Lua host. Socket ownership,
//! blocking I/O, JSON decoding and dispatch remain with the existing callers.

use core::ffi::c_void;
use m_ffi::{guard_ffi, MError, M_OK};

/// Incremental NUL-delimited framing, without interpreting or validating bytes.
#[derive(Default)]
pub struct NulFramer {
    bytes: Vec<u8>,
    consumed: usize,
    scanned: usize,
    #[cfg(any(test, feature = "bench-metrics"))]
    inspected: usize,
    #[cfg(any(test, feature = "bench-metrics"))]
    moved: usize,
    #[cfg(any(test, feature = "bench-metrics"))]
    growths: usize,
}

impl NulFramer {
    /// Append another transport chunk. Previously returned frames are invalidated.
    pub fn push(&mut self, input: &[u8]) -> Result<(), MError> {
        if self.consumed != 0 {
            #[cfg(any(test, feature = "bench-metrics"))]
            {
                self.moved += self.bytes.len() - self.consumed;
            }
            self.bytes.copy_within(self.consumed.., 0);
            self.bytes.truncate(self.bytes.len() - self.consumed);
            self.scanned -= self.consumed;
            self.consumed = 0;
        }
        #[cfg(any(test, feature = "bench-metrics"))]
        let previous_capacity = self.bytes.capacity();
        self.bytes
            .try_reserve(input.len())
            .map_err(|_| MError::nomem("IPC NUL buffer allocation failed"))?;
        #[cfg(any(test, feature = "bench-metrics"))]
        {
            self.growths += usize::from(self.bytes.capacity() != previous_capacity);
        }
        self.bytes.extend_from_slice(input);
        Ok(())
    }

    /// Return the next nonempty frame. The borrow ends before another operation.
    /// An incomplete suffix is retained, and already inspected bytes are not rescanned.
    pub fn next_frame(&mut self) -> Option<&[u8]> {
        while self.scanned < self.bytes.len() {
            let remaining = &self.bytes[self.scanned..];
            let delimiter = remaining.iter().position(|&byte| byte == 0);
            #[cfg(any(test, feature = "bench-metrics"))]
            {
                self.inspected += delimiter.map_or(remaining.len(), |offset| offset + 1);
            }
            let Some(offset) = delimiter else {
                self.scanned = self.bytes.len();
                return None;
            };
            let end = self.scanned + offset;
            let start = self.consumed;
            self.scanned = end + 1;
            self.consumed = self.scanned;
            if end != start {
                return Some(&self.bytes[start..end]);
            }
        }
        None
    }

    /// Benchmark-only counters; compiled out of normal builds.
    #[cfg(feature = "bench-metrics")]
    pub fn work_counts(&self) -> (usize, usize, usize) {
        (self.inspected, self.moved, self.growths)
    }
}

/// Reusable storage for a length-prefixed RPC payload. The header stays on the
/// caller's stack; payload bytes are read directly into this buffer.
pub struct FrameBuffer {
    bytes: Vec<u8>,
    max_frame: u32,
    #[cfg(any(test, feature = "bench-metrics"))]
    growths: usize,
}

impl FrameBuffer {
    pub fn new(max_frame: u32) -> Result<Self, MError> {
        if max_frame == 0 {
            return Err(MError::invalid_input("IPC frame limit must be nonzero"));
        }
        Ok(Self {
            bytes: Vec::new(),
            max_frame,
            #[cfg(any(test, feature = "bench-metrics"))]
            growths: 0,
        })
    }

    /// Validate the existing four-byte little-endian wire header and prepare
    /// writable storage, retaining capacity across subsequent messages.
    pub fn prepare(&mut self, header: [u8; 4]) -> Result<&mut [u8], MError> {
        let length = u32::from_le_bytes(header);
        if length == 0 || length > self.max_frame {
            return Err(MError::invalid_input("invalid IPC frame length"));
        }
        let length = length as usize;
        #[cfg(any(test, feature = "bench-metrics"))]
        let previous_capacity = self.bytes.capacity();
        self.bytes
            .try_reserve(length.saturating_sub(self.bytes.len()))
            .map_err(|_| MError::nomem("IPC frame buffer allocation failed"))?;
        #[cfg(any(test, feature = "bench-metrics"))]
        {
            self.growths += usize::from(self.bytes.capacity() != previous_capacity);
        }
        // Keep initialized storage at the largest received size. Shrinking the
        // Vec would zero bytes again on the next larger message, immediately
        // before recv overwrites them. Only expose this frame's declared range.
        if self.bytes.len() < length {
            self.bytes.resize(length, 0);
        }
        Ok(&mut self.bytes[..length])
    }

    /// Benchmark-only allocation growth count; compiled out of normal builds.
    #[cfg(feature = "bench-metrics")]
    pub fn capacity_growths(&self) -> usize {
        self.growths
    }
}

fn status(f: impl FnOnce() -> Result<(), MError>) -> i32 {
    // No error text is required by the existing bool-returning transport APIs.
    unsafe { guard_ffi(core::ptr::null_mut(), 0, f) }
}

/// Create a NUL framer, or return null if construction panics. Calls on one
/// handle must be externally serialized. No frame-size limit is introduced.
#[no_mangle]
pub extern "C" fn m_ipc_nul_create() -> *mut c_void {
    std::panic::catch_unwind(|| Box::into_raw(Box::<NulFramer>::default()).cast())
        .unwrap_or(core::ptr::null_mut())
}

/// Append bytes. Returns zero on success or a shared negative M_ERR_* status.
///
/// # Safety
/// handle must be live and exclusively borrowed. data must be readable for len
/// bytes; null is permitted only for zero length. Invalidates borrowed frames.
/// The input must not alias storage borrowed from this handle.
#[no_mangle]
pub unsafe extern "C" fn m_ipc_nul_push(handle: *mut c_void, data: *const u8, len: usize) -> i32 {
    status(|| {
        if handle.is_null() || (data.is_null() && len != 0) {
            return Err(MError::invalid_input("invalid IPC NUL input"));
        }
        let input = if len == 0 {
            &[]
        } else {
            // SAFETY: the caller supplies len readable bytes.
            unsafe { core::slice::from_raw_parts(data, len) }
        };
        unsafe { &mut *handle.cast::<NulFramer>() }.push(input)
    })
}

/// Get a borrowed nonempty frame: 1 means a frame, 0 means incomplete input,
/// and a negative value means an error. Outputs are null/zero when no frame.
///
/// # Safety
/// handle must be live and exclusively borrowed; outputs must be writable.
/// Returned bytes are valid only until the next operation on this handle.
#[no_mangle]
pub unsafe extern "C" fn m_ipc_nul_next(
    handle: *mut c_void,
    out_data: *mut *const u8,
    out_len: *mut usize,
) -> i32 {
    let mut ready = false;
    let result = status(|| {
        if !out_data.is_null() {
            unsafe { *out_data = core::ptr::null() };
        }
        if !out_len.is_null() {
            unsafe { *out_len = 0 };
        }
        if handle.is_null() || out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("invalid IPC NUL outputs"));
        }
        if let Some(frame) = unsafe { &mut *handle.cast::<NulFramer>() }.next_frame() {
            unsafe {
                *out_data = frame.as_ptr();
                *out_len = frame.len();
            }
            ready = true;
        }
        Ok(())
    });
    if result == M_OK && ready {
        1
    } else {
        result
    }
}

/// Destroy a framer and invalidate its borrowed frames.
///
/// # Safety
/// handle must be null or a live, exclusively owned framer.
#[no_mangle]
pub unsafe extern "C" fn m_ipc_nul_destroy(handle: *mut c_void) {
    let _ = status(|| {
        if !handle.is_null() {
            drop(unsafe { Box::from_raw(handle.cast::<NulFramer>()) });
        }
        Ok(())
    });
}

/// Create reusable RPC payload storage with the caller's existing frame limit.
/// Returns null when max_frame is zero or construction fails.
#[no_mangle]
pub extern "C" fn m_ipc_frame_buffer_create(max_frame: u32) -> *mut c_void {
    std::panic::catch_unwind(|| {
        FrameBuffer::new(max_frame)
            .map(|buffer| Box::into_raw(Box::new(buffer)).cast())
            .unwrap_or(core::ptr::null_mut())
    })
    .unwrap_or(core::ptr::null_mut())
}

/// Validate a four-byte LE header and return writable payload storage. Returns
/// zero on success, or a negative M_ERR_* status with null/zero outputs.
///
/// # Safety
/// handle must be live and exclusively borrowed; header must be readable for
/// header_len bytes and outputs writable. header_len must be four. The returned
/// storage is valid until the next prepare/destroy. Fill and decode the payload
/// before another prepare, including before reentrant RPC dispatch.
/// The header and output pointers must not alias storage owned by this handle.
#[no_mangle]
pub unsafe extern "C" fn m_ipc_frame_buffer_prepare(
    handle: *mut c_void,
    header: *const u8,
    header_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    status(|| {
        if !out_data.is_null() {
            unsafe { *out_data = core::ptr::null_mut() };
        }
        if !out_len.is_null() {
            unsafe { *out_len = 0 };
        }
        if handle.is_null()
            || header.is_null()
            || header_len != 4
            || out_data.is_null()
            || out_len.is_null()
        {
            return Err(MError::invalid_input("invalid IPC frame buffer input"));
        }
        let header = unsafe { core::slice::from_raw_parts(header, 4) };
        let bytes = unsafe { &mut *handle.cast::<FrameBuffer>() }
            .prepare([header[0], header[1], header[2], header[3]])?;
        unsafe {
            *out_data = bytes.as_mut_ptr();
            *out_len = bytes.len();
        }
        Ok(())
    })
}

/// Destroy RPC storage.
///
/// # Safety
/// handle must be null or a live, exclusively owned frame buffer.
#[no_mangle]
pub unsafe extern "C" fn m_ipc_frame_buffer_destroy(handle: *mut c_void) {
    let _ = status(|| {
        if !handle.is_null() {
            drop(unsafe { Box::from_raw(handle.cast::<FrameBuffer>()) });
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(framer: &mut NulFramer, frames: &mut Vec<Vec<u8>>) {
        while let Some(frame) = framer.next_frame() {
            frames.push(frame.to_vec());
        }
    }

    #[test]
    fn every_partition_preserves_frames_empty_delimiters_and_raw_bytes() {
        let input = b"\0alpha\0\0\xffbeta\0suffix";
        let expected = vec![b"alpha".to_vec(), b"\xffbeta".to_vec()];
        for first in 0..=input.len() {
            for second in first..=input.len() {
                let mut framer = NulFramer::default();
                let mut frames = Vec::new();
                for chunk in [&input[..first], &input[first..second], &input[second..]] {
                    framer.push(chunk).unwrap();
                    drain(&mut framer, &mut frames);
                }
                assert_eq!(frames, expected);
                assert_eq!(framer.inspected, input.len());
                framer.push(b"!\0").unwrap();
                assert_eq!(framer.next_frame(), Some(b"suffix!".as_slice()));
                assert!(framer.next_frame().is_none());
            }
        }
    }

    #[test]
    fn fragmented_large_frame_is_scanned_once_and_has_no_new_size_limit() {
        let input = vec![b'x'; 5 * 1024 * 1024];
        let mut framer = NulFramer::default();
        for chunk in input.chunks(4096) {
            framer.push(chunk).unwrap();
            assert!(framer.next_frame().is_none());
        }
        assert_eq!(framer.inspected, input.len());
        framer.push(b"\0").unwrap();
        assert_eq!(framer.next_frame(), Some(input.as_slice()));
        assert_eq!(framer.inspected, input.len() + 1);
        assert!(framer.next_frame().is_none());
    }

    #[test]
    fn completed_frames_are_compacted_once_on_the_next_push() {
        let mut framer = NulFramer::default();
        framer.push(b"a\0bb\0tail").unwrap();
        assert_eq!(framer.next_frame(), Some(b"a".as_slice()));
        assert_eq!(framer.next_frame(), Some(b"bb".as_slice()));
        assert!(framer.next_frame().is_none());
        assert_eq!(framer.moved, 0, "draining frames does not move suffixes");
        framer.push(b"!\0").unwrap();
        assert_eq!(framer.moved, 4);
        assert_eq!(framer.next_frame(), Some(b"tail!".as_slice()));
        assert!(framer.next_frame().is_none());
        assert_eq!(framer.inspected, 11);
        framer.push(b"last\0").unwrap();
        assert_eq!(
            framer.moved, 4,
            "a fully consumed buffer has no suffix to move"
        );
        assert_eq!(framer.next_frame(), Some(b"last".as_slice()));
    }

    #[test]
    fn frame_buffer_checks_little_endian_limits_and_reuses_capacity() {
        let mut buffer = FrameBuffer::new(16 * 1024 * 1024).unwrap();
        assert!(buffer.prepare(0_u32.to_le_bytes()).is_err());
        assert!(buffer
            .prepare((16 * 1024 * 1024 + 1_u32).to_le_bytes())
            .is_err());
        let first = buffer.prepare([0, 1, 0, 0]).unwrap();
        assert_eq!(first.len(), 256);
        first[0] = 42;
        let ptr = first.as_ptr();
        let capacity = buffer.bytes.capacity();
        let second = buffer.prepare(128_u32.to_le_bytes()).unwrap();
        assert_eq!(second.as_ptr(), ptr);
        assert_eq!(second[0], 42);
        assert_eq!(buffer.bytes.capacity(), capacity);
        assert_eq!(
            buffer.bytes.len(),
            256,
            "initialized high-water storage is retained"
        );
        assert_eq!(
            buffer
                .prepare((16 * 1024 * 1024_u32).to_le_bytes())
                .unwrap()
                .len(),
            16 * 1024 * 1024
        );
    }

    #[test]
    fn ffi_initializes_error_outputs_and_borrows_valid_storage() {
        unsafe {
            let mut data = core::ptr::dangling();
            let mut len = 99;
            assert!(m_ipc_nul_next(core::ptr::null_mut(), &mut data, &mut len) < 0);
            assert!(data.is_null());
            assert_eq!(len, 0);
            let framer = m_ipc_nul_create();
            assert!(!framer.is_null());
            assert_eq!(m_ipc_nul_push(framer, core::ptr::null(), 0), 0);
            assert!(m_ipc_nul_push(framer, core::ptr::null(), 1) < 0);
            assert_eq!(m_ipc_nul_push(framer, b"a\0b".as_ptr(), 3), 0);
            assert_eq!(m_ipc_nul_next(framer, &mut data, &mut len), 1);
            assert_eq!(core::slice::from_raw_parts(data, len), b"a");
            assert_eq!(m_ipc_nul_next(framer, &mut data, &mut len), 0);
            assert!(data.is_null());
            assert_eq!(len, 0);
            m_ipc_nul_destroy(framer);
            m_ipc_nul_destroy(core::ptr::null_mut());

            assert!(m_ipc_frame_buffer_create(0).is_null());
            let buffer = m_ipc_frame_buffer_create(1024);
            let mut writable = core::ptr::dangling_mut();
            let header = 8_u32.to_le_bytes();
            assert!(
                m_ipc_frame_buffer_prepare(buffer, header.as_ptr(), 3, &mut writable, &mut len) < 0
            );
            assert!(writable.is_null());
            assert_eq!(len, 0);
            assert_eq!(
                m_ipc_frame_buffer_prepare(buffer, header.as_ptr(), 4, &mut writable, &mut len),
                0
            );
            assert_eq!(len, 8);
            core::slice::from_raw_parts_mut(writable, len).copy_from_slice(b"payload!");
            let ptr = writable;
            assert_eq!(
                m_ipc_frame_buffer_prepare(buffer, header.as_ptr(), 4, &mut writable, &mut len),
                0
            );
            assert_eq!(ptr, writable);
            assert_eq!(core::slice::from_raw_parts(writable, len), b"payload!");
            m_ipc_frame_buffer_destroy(buffer);
            m_ipc_frame_buffer_destroy(core::ptr::null_mut());
        }
    }
}
