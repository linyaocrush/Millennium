//! MEP wire framing helpers.
//!
//! MEP frames are `[4-byte little-endian payload length][MessagePack payload]`.
//! The server rejects zero-length frames and frames larger than
//! `MAX_MESSAGE_SIZE` (4 MiB); `plugin_ipc` frames use the same layout with a
//! larger 16 MiB cap.

use m_ffi::MError;

/// Validate a 4-byte frame header and return the declared payload length.
pub fn parse_header(header: &[u8], max_size: u32) -> Result<u32, MError> {
    if header.len() != 4 {
        return Err(MError::invalid_input(
            "frame: header must be exactly 4 bytes",
        ));
    }
    let length = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    if length == 0 {
        return Err(MError::invalid_input("frame: payload length is zero"));
    }
    if length > max_size {
        return Err(MError::invalid_input(format!(
            "frame: payload length {length} exceeds maximum {max_size}"
        )));
    }
    Ok(length)
}

/// Serialize a 4-byte little-endian frame header for `payload_len`.
pub fn write_header(payload_len: u32, out_header: &mut [u8]) -> Result<(), MError> {
    if out_header.len() != 4 {
        return Err(MError::invalid_input(
            "frame: header buffer must be exactly 4 bytes",
        ));
    }
    out_header.copy_from_slice(&payload_len.to_le_bytes());
    Ok(())
}

/// Parse a complete, tightly-sized frame into its payload.
pub fn parse_frame(frame: &[u8], max_size: u32) -> Result<Vec<u8>, MError> {
    if frame.len() < 4 {
        return Err(MError::invalid_input("frame: truncated header"));
    }
    let payload_len = parse_header(&frame[..4], max_size)? as usize;
    let total = 4usize
        .checked_add(payload_len)
        .ok_or_else(|| MError::invalid_input("frame: payload length overflows address space"))?;
    if frame.len() < total {
        return Err(MError::invalid_input("frame: truncated payload"));
    }
    if frame.len() > total {
        return Err(MError::invalid_input("frame: trailing bytes after payload"));
    }
    Ok(frame[4..total].to_vec())
}

/// Serialize a payload into a complete `[len LE][payload]` frame.
pub fn serialize_frame(payload: &[u8]) -> Result<Vec<u8>, MError> {
    if (payload.len() as u64) > u32::MAX as u64 {
        return Err(MError::invalid_input(
            "frame: payload is too large for a 32-bit length header",
        ));
    }
    let total = payload
        .len()
        .checked_add(4)
        .ok_or_else(|| MError::invalid_input("frame: frame length overflows address space"))?;
    let mut out = m_ffi::try_alloc_zeroed(total)?;
    out[..4].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out[4..].copy_from_slice(payload);
    Ok(out)
}
