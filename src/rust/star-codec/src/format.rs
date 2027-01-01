//! STAR container parsing helpers migrated from the C++ engine.
//!
//! Implements bounded layout loading, XOR deobfuscation, parity-stream
//! stripping, sub-entry parsing and the raw asset index walk exactly matching
//! the previous C++ behavior (including partial entries on truncated asset
//! tables).

use crate::decompress::star_decompress;
use ed25519_dalek::{Signature, VerifyingKey};
use m_ffi::MError;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

const STAR_MAGIC: [u8; 4] = *b"STAR";
const STAR_PARITY_SEED: u32 = 0xA7C3_E91F;
const STAR_STRIDE: usize = 64;
const STAR_XOR_KEY: u8 = 0x4D;
const FLAG_OBFUSCATED: u8 = 0x40;
const FLAG_COMPRESSED: u8 = 0x80;
const STAR_FLAG_SIGNED: u8 = 0x01;

const STARLIGHT_PUBLIC_KEY: [u8; 32] = [
    0x5d, 0x59, 0x4a, 0x76, 0x85, 0x70, 0x4c, 0x2d, 0xea, 0xda, 0x65, 0x95, 0x40, 0xf5, 0x7a, 0x24,
    0xce, 0x5d, 0x65, 0x13, 0xf9, 0x88, 0x30, 0xaa, 0x37, 0x1f, 0xfb, 0x10, 0x77, 0xf4, 0x69, 0xfb,
];

const SEC_METADATA: u8 = 0x01;
const SEC_BACKEND: u8 = 0x02;
pub(crate) const SEC_FRONTEND: u8 = 0x03;
pub(crate) const SEC_WEBKIT: u8 = 0x04;
const SEC_ASSETS: u8 = 0x05;

const META_FLAG_DEFERRED: u32 = 0x0001;
const META_FLAG_REQUIRED: u32 = 0x0002;

const FORMAT_VERSION: u8 = 2;
const STAR_HEADER_SIZE: usize = 12;
const STAR_ENTRY_SIZE: usize = 256;
const MAX_SHIM_SIZE: u32 = 4 * 1024 * 1024;
const MAX_SECTION_SIZE: u64 = 256 * 1024 * 1024;
const MAX_SECTIONS: u8 = 32;

fn read_u16_le(p: &[u8]) -> u16 {
    u16::from_le_bytes([p[0], p[1]])
}

fn read_u32_le(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

fn read_u64_le(p: &[u8]) -> u64 {
    u64::from_le_bytes([p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7]])
}

fn fnv1a_step(hash: u32, byte: u8) -> u32 {
    (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
}

fn fnv1a_hash_bytes(data: &[u8]) -> u32 {
    data.iter()
        .fold(0x811c_9dc5u32, |hash, &byte| fnv1a_step(hash, byte))
}

fn fnv1a_u32(state: u32, value: u32) -> u32 {
    let mut state = fnv1a_step(state, (value & 0xFF) as u8);
    state = fnv1a_step(state, ((value >> 8) & 0xFF) as u8);
    state = fnv1a_step(state, ((value >> 16) & 0xFF) as u8);
    state = fnv1a_step(state, ((value >> 24) & 0xFF) as u8);
    state
}

#[derive(Clone, Copy, Debug)]
struct Section {
    id: u8,
    encode_flags: u8,
    meta_flags: u32,
    offset: u64,
    length: u64,
}

struct LoadedStar {
    star_start: usize,
    sections: Vec<Section>,
    file_data: Vec<u8>,
}

fn xor_decode(data: &mut [u8]) {
    for (i, byte) in data.iter_mut().enumerate() {
        *byte ^= STAR_XOR_KEY ^ (i & 0xFF) as u8;
    }
}

fn strip_parity(woven: &[u8]) -> Result<Vec<u8>, MError> {
    if woven.is_empty() {
        return Ok(Vec::new());
    }

    let mut out = Vec::with_capacity(woven.len());
    let mut rolling: u32 = STAR_PARITY_SEED;
    let mut expected_idx: u32 = 0;
    let mut pos: usize = 0;

    while pos < woven.len() {
        if woven.len() - pos < 12 {
            return Err(MError::invalid_input(format!(
                "truncated parity stream at block {expected_idx}"
            )));
        }

        let data_end = core::cmp::min(pos.saturating_add(STAR_STRIDE), woven.len() - 12);
        let pb = &woven[data_end..data_end + 12];
        let stored_xor = read_u32_le(&pb[0..4]);
        let stored_roll = read_u32_le(&pb[4..8]);
        let stored_index = read_u32_le(&pb[8..12]);

        let mut xor_check: u32 = 0;
        for &byte in &woven[pos..data_end] {
            xor_check ^= u32::from(byte);
        }

        let expected_roll = fnv1a_u32(rolling, xor_check);

        if stored_xor != xor_check {
            return Err(MError::invalid_input(format!(
                "parity xor mismatch at block {expected_idx}"
            )));
        }
        if stored_roll != expected_roll {
            return Err(MError::invalid_input(format!(
                "parity chain broken at block {expected_idx}"
            )));
        }
        if stored_index != expected_idx {
            return Err(MError::invalid_input(format!(
                "parity block reordered at block {expected_idx}"
            )));
        }

        out.extend_from_slice(&woven[pos..data_end]);
        rolling = expected_roll;
        expected_idx = expected_idx.wrapping_add(1);
        pos = data_end + 12;
    }

    Ok(out)
}

fn decode_section(file_data: &[u8], star_start: usize, sec: &Section) -> Result<Vec<u8>, MError> {
    let sec_offset = sec.offset as usize;
    let sec_length = sec.length as usize;

    if sec.encode_flags == 0 {
        // Raw section, no encoding; return bytes directly.
        if star_start > file_data.len() || sec_offset > file_data.len() - star_start {
            return Err(MError::invalid_input(format!(
                "section 0x{:02x} out of bounds",
                sec.id
            )));
        }
        let abs_start = star_start + sec_offset;
        if sec_length > file_data.len() - abs_start {
            return Err(MError::invalid_input(format!(
                "section 0x{:02x} out of bounds",
                sec.id
            )));
        }
        return Ok(file_data[abs_start..abs_start + sec_length].to_vec());
    }

    if star_start > file_data.len() || sec_offset > file_data.len() - star_start {
        return Err(MError::invalid_input(format!(
            "section 0x{:02x} offset overflow",
            sec.id
        )));
    }
    let abs_start = star_start + sec_offset;
    if sec_length > file_data.len() - abs_start {
        return Err(MError::invalid_input(format!(
            "section 0x{:02x} extends beyond file",
            sec.id
        )));
    }

    let mut blob = file_data[abs_start..abs_start + sec_length].to_vec();
    if (sec.encode_flags & FLAG_OBFUSCATED) != 0 {
        xor_decode(&mut blob);
    }

    let stripped = strip_parity(&blob)?;

    if (sec.encode_flags & FLAG_COMPRESSED) != 0 {
        star_decompress(&stripped)
    } else {
        Ok(stripped)
    }
}

struct SubEntry {
    name: Vec<u8>,
    data: Vec<u8>,
}

fn parse_sub_entries(data: &[u8]) -> Result<Vec<SubEntry>, MError> {
    if data.len() < 4 {
        return Err(MError::invalid_input("sub-entry table too short"));
    }

    let count = read_u32_le(&data[0..4]) as usize;
    if count > (data.len() - 4) / 6 {
        return Err(MError::invalid_input(
            "sub-entry count exceeds table bounds",
        ));
    }

    let mut entries = Vec::with_capacity(count);
    let mut pos: usize = 4;

    for i in 0..count {
        if data.len() - pos < 6 {
            return Err(MError::invalid_input(format!(
                "sub-entry {i} header truncated"
            )));
        }

        let name_len = read_u16_le(&data[pos..pos + 2]) as usize;
        let data_len = read_u32_le(&data[pos + 2..pos + 6]) as usize;
        pos += 6;

        if name_len > data.len() - pos {
            return Err(MError::invalid_input(format!(
                "sub-entry {i} data truncated"
            )));
        }
        let after_name = pos + name_len;
        if data_len > data.len() - after_name {
            return Err(MError::invalid_input(format!(
                "sub-entry {i} data truncated"
            )));
        }

        let name = data[pos..after_name].to_vec();
        let entry_data = data[after_name..after_name + data_len].to_vec();
        entries.push(SubEntry {
            name,
            data: entry_data,
        });
        pos += name_len + data_len;
    }

    Ok(entries)
}

fn extract_primary_entry(entries: &[SubEntry], preferred_name: &[u8]) -> Vec<u8> {
    for entry in entries {
        if entry.name == preferred_name {
            return entry.data.clone();
        }
    }
    for entry in entries {
        if !entry.name.is_empty() && entry.name.last() != Some(&b'/') {
            return entry.data.clone();
        }
    }
    Vec::new()
}

fn load_bounded(path: &Path) -> Result<LoadedStar, MError> {
    let io_error = |error: std::io::Error| MError::io(error.to_string());
    let invalid = || MError::invalid_input("failed bounded load");
    let mut f = File::open(path).map_err(io_error)?;

    f.seek(SeekFrom::End(0)).map_err(io_error)?;
    let file_size = f.stream_position().map_err(io_error)? as usize;

    if file_size < 8 {
        return Err(invalid());
    }

    f.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let mut prefix = [0u8; 4];
    f.read_exact(&mut prefix).map_err(io_error)?;

    let star_start: usize;
    if prefix != STAR_MAGIC {
        let shim_len = read_u32_le(&prefix);
        if shim_len > MAX_SHIM_SIZE || 4usize.saturating_add(shim_len as usize) > file_size {
            return Err(invalid());
        }
        star_start = 4 + shim_len as usize;
        f.seek(SeekFrom::Start(star_start as u64))
            .map_err(io_error)?;
    } else {
        star_start = 0;
        f.seek(SeekFrom::Start(0)).map_err(io_error)?;
    }

    if star_start
        .checked_add(STAR_HEADER_SIZE)
        .ok_or_else(invalid)?
        > file_size
    {
        return Err(invalid());
    }

    let mut hdr = [0u8; STAR_HEADER_SIZE];
    f.read_exact(&mut hdr).map_err(io_error)?;
    if hdr[0..4] != STAR_MAGIC {
        return Err(invalid());
    }
    if hdr[4] != FORMAT_VERSION {
        return Err(invalid());
    }

    let section_count = hdr[6];
    if section_count > MAX_SECTIONS {
        return Err(invalid());
    }

    let table_bytes = usize::from(section_count) * STAR_ENTRY_SIZE;
    if star_start
        .checked_add(STAR_HEADER_SIZE)
        .ok_or_else(invalid)?
        .checked_add(table_bytes)
        .ok_or_else(invalid)?
        > file_size
    {
        return Err(invalid());
    }

    let mut table = vec![0u8; table_bytes];
    f.read_exact(&mut table).map_err(io_error)?;

    let mut sections = Vec::with_capacity(usize::from(section_count));
    let mut max_eager_end: u64 = 0;

    for i in 0..usize::from(section_count) {
        let e = &table[i * STAR_ENTRY_SIZE..(i + 1) * STAR_ENTRY_SIZE];
        let s = Section {
            id: e[0],
            encode_flags: e[1],
            meta_flags: read_u32_le(&e[4..8]),
            offset: read_u64_le(&e[8..16]),
            length: read_u64_le(&e[16..24]),
        };

        // Unknown required section -> reject the bounded load.
        if (s.meta_flags & META_FLAG_REQUIRED) != 0
            && !matches!(
                s.id,
                SEC_METADATA | SEC_BACKEND | SEC_FRONTEND | SEC_WEBKIT | SEC_ASSETS
            )
        {
            return Err(invalid());
        }

        sections.push(s);

        if (s.meta_flags & META_FLAG_DEFERRED) == 0 {
            if s.length > MAX_SECTION_SIZE {
                return Err(invalid());
            }
            let end = s.offset.wrapping_add(s.length);
            if end > max_eager_end {
                max_eager_end = end;
            }
        }
    }

    // Read only the non-deferred portion plus the trailing signature slot.
    let read_limit_calc = star_start
        .wrapping_add(max_eager_end as usize)
        .wrapping_add(64);
    let read_limit = core::cmp::min(file_size, read_limit_calc);
    f.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let mut file_data = vec![0u8; read_limit];
    f.read_exact(&mut file_data).map_err(io_error)?;

    Ok(LoadedStar {
        star_start,
        sections,
        file_data,
    })
}

pub(crate) fn read_javascript(path: &Path, target_id: u8) -> Result<Vec<u8>, MError> {
    let Ok(loaded) = load_bounded(path) else {
        return Ok(Vec::new());
    };

    for sec in &loaded.sections {
        if sec.id != target_id {
            continue;
        }
        let decoded = decode_section(&loaded.file_data, loaded.star_start, sec)?;
        let entries = parse_sub_entries(&decoded)?;
        return Ok(extract_primary_entry(&entries, b"bundle.js"));
    }

    Ok(Vec::new())
}

fn verify_ed25519_signature(message: &[u8], signature: &[u8; 64], public_key: &[u8; 32]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(public_key) else {
        return false;
    };
    let signature = Signature::from_bytes(signature);
    key.verify_strict(message, &signature).is_ok()
}

fn star_is_trusted(star_hdr: &[u8], star_start: usize, sections: &[Section], data: &[u8]) -> bool {
    if star_hdr.len() < 8 || (star_hdr[7] & STAR_FLAG_SIGNED) == 0 {
        return false;
    }

    // Content sections must not be deferred in a signed file: deferred data
    // falls outside the signed region and could be swapped without detection.
    for section in sections {
        if section.id != SEC_ASSETS && (section.meta_flags & META_FLAG_DEFERRED) != 0 {
            return false;
        }
    }

    let mut max_eager_end: u64 = 0;
    for section in sections {
        if (section.meta_flags & META_FLAG_DEFERRED) == 0 {
            let end = section.offset.wrapping_add(section.length);
            if end > max_eager_end {
                max_eager_end = end;
            }
        }
    }

    let sig_start = star_start.wrapping_add(max_eager_end as usize);
    let Some(sig_end) = sig_start.checked_add(64) else {
        return false;
    };
    if data.len() < sig_end {
        return false;
    }
    let signature: &[u8; 64] = match data[sig_start..sig_end].try_into() {
        Ok(signature) => signature,
        Err(_) => return false,
    };
    verify_ed25519_signature(&data[..sig_start], signature, &STARLIGHT_PUBLIC_KEY)
}

fn parse_metadata(raw: &[u8]) -> Result<Value, MError> {
    let mut cursor = Cursor::new(raw);
    let metadata = {
        let mut deserializer = rmp_serde::Deserializer::new(&mut cursor);
        Value::deserialize(&mut deserializer).map_err(|err| {
            MError::invalid_input(format!("metadata msgpack decode failed: {err}"))
        })?
    };
    if cursor.position() != raw.len() as u64 {
        return Err(MError::invalid_input(
            "metadata msgpack decode failed: trailing bytes",
        ));
    }
    Ok(metadata)
}

fn metadata_string(metadata: &serde_json::Map<String, Value>, key: &str) -> String {
    metadata
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub(crate) fn parse_plugin(path: &Path) -> Result<Value, MError> {
    let loaded = load_bounded(path)?;
    let star_start = loaded.star_start;
    if loaded.file_data.len() < star_start + STAR_HEADER_SIZE {
        return Err(MError::invalid_input("truncated STAR header"));
    }
    let star_hdr = &loaded.file_data[star_start..star_start + STAR_HEADER_SIZE];

    let is_trusted = star_is_trusted(star_hdr, star_start, &loaded.sections, &loaded.file_data);

    if star_start > 0 {
        let stored_hash = read_u32_le(&star_hdr[8..12]);
        let shim_len = read_u32_le(&loaded.file_data[0..4]);
        let shim_end = 4usize
            .checked_add(shim_len as usize)
            .ok_or_else(|| MError::invalid_input("shim length overflow"))?;
        if shim_end > loaded.file_data.len() {
            return Err(MError::invalid_input("shim integrity check failed"));
        }
        let computed = fnv1a_hash_bytes(&loaded.file_data[4..shim_end]);
        if computed != stored_hash {
            return Err(MError::invalid_input(format!(
                "shim integrity check failed (stored {stored_hash:08x}, computed {computed:08x})"
            )));
        }
    }

    let find_section = |id: u8| loaded.sections.iter().find(|section| section.id == id);
    let meta_sec = find_section(SEC_METADATA)
        .ok_or_else(|| MError::invalid_input("STAR has no metadata section"))?;

    let raw_metadata = decode_section(&loaded.file_data, star_start, meta_sec)?;
    let metadata = parse_metadata(&raw_metadata)?;
    let object = metadata
        .as_object()
        .ok_or_else(|| MError::invalid_input("metadata is not an object"))?;

    let plugin_id = object
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| MError::invalid_input("metadata is missing string field 'id'"))?
        .to_string();
    let plugin_name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| MError::invalid_input("metadata is missing string field 'name'"))?
        .to_string();

    let has_backend = find_section(SEC_BACKEND).is_some();
    let has_frontend_js = find_section(SEC_FRONTEND).is_some();
    let has_webkit_js = find_section(SEC_WEBKIT).is_some();
    let backend_entry = metadata_string(object, "entry");
    if has_backend && backend_entry.is_empty() {
        return Err(MError::invalid_input(
            "backend section present but metadata is missing 'entry'",
        ));
    }

    let mut plugin_json = serde_json::Map::new();
    plugin_json.insert("name".to_string(), Value::String(plugin_id.clone()));
    plugin_json.insert(
        "common_name".to_string(),
        Value::String(plugin_name.clone()),
    );
    plugin_json.insert(
        "description".to_string(),
        Value::String(metadata_string(object, "description")),
    );
    plugin_json.insert(
        "author".to_string(),
        Value::String(metadata_string(object, "author")),
    );
    plugin_json.insert(
        "version".to_string(),
        Value::String(metadata_string(object, "version")),
    );
    plugin_json.insert(
        "sourceCommit".to_string(),
        Value::String(metadata_string(object, "sourceCommit")),
    );
    plugin_json.insert("backendType".to_string(), Value::String("lua".to_string()));
    plugin_json.insert("useBackend".to_string(), Value::Bool(has_backend));
    plugin_json.insert("trusted".to_string(), Value::Bool(is_trusted));

    for field in ["requires", "dependencies"] {
        if let Some(value) = object.get(field) {
            if value.is_array() {
                plugin_json.insert(field.to_string(), value.clone());
            }
        }
    }

    Ok(json!({
        "plugin_json": Value::Object(plugin_json),
        "plugin_name": plugin_id,
        "is_trusted": is_trusted,
        "has_frontend_js": has_frontend_js,
        "has_webkit_js": has_webkit_js,
        "backend_entry": backend_entry,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AssetRecord {
    pub name: Vec<u8>,
    pub file_offset: usize,
    pub compressed_length: usize,
    pub uncompressed_length: usize,
}

pub(crate) fn read_asset_index(path: &Path) -> Result<Vec<AssetRecord>, MError> {
    let mut result = Vec::new();
    let Ok(mut f) = File::open(path) else {
        return Ok(result);
    };

    if f.seek(SeekFrom::End(0)).is_err() {
        return Ok(result);
    }
    let Ok(end_pos) = f.stream_position() else {
        return Ok(result);
    };
    let file_size = end_pos as usize;

    if file_size < 8 {
        return Ok(result);
    }
    if f.seek(SeekFrom::Start(0)).is_err() {
        return Ok(result);
    }

    let mut prefix = [0u8; 4];
    if f.read_exact(&mut prefix).is_err() {
        return Ok(result);
    }

    let star_start: usize;
    if prefix != STAR_MAGIC {
        let shim_len = read_u32_le(&prefix);
        if shim_len > MAX_SHIM_SIZE || 4usize.saturating_add(shim_len as usize) > file_size {
            return Ok(result);
        }
        star_start = 4 + shim_len as usize;
        if f.seek(SeekFrom::Start(star_start as u64)).is_err() {
            return Ok(result);
        }
    } else {
        star_start = 0;
        if f.seek(SeekFrom::Start(0)).is_err() {
            return Ok(result);
        }
    }

    if star_start
        .checked_add(STAR_HEADER_SIZE)
        .is_none_or(|v| v > file_size)
    {
        return Ok(result);
    }
    let mut hdr = [0u8; STAR_HEADER_SIZE];
    if f.read_exact(&mut hdr).is_err() {
        return Ok(result);
    }
    if hdr[0..4] != STAR_MAGIC || hdr[4] != FORMAT_VERSION {
        return Ok(result);
    }

    let section_count = hdr[6];
    if section_count > MAX_SECTIONS {
        return Ok(result);
    }

    let table_bytes = usize::from(section_count) * STAR_ENTRY_SIZE;
    if star_start
        .checked_add(STAR_HEADER_SIZE)
        .and_then(|v| v.checked_add(table_bytes))
        .is_none_or(|v| v > file_size)
    {
        return Ok(result);
    }

    let mut table = vec![0u8; table_bytes];
    if f.read_exact(&mut table).is_err() {
        return Ok(result);
    }

    // Find assets section (first matching entry).
    let mut asset_entry: Option<&[u8]> = None;
    for i in 0..usize::from(section_count) {
        let e = &table[i * STAR_ENTRY_SIZE..(i + 1) * STAR_ENTRY_SIZE];
        if e[0] == SEC_ASSETS {
            asset_entry = Some(e);
            break;
        }
    }
    let Some(asset_entry) = asset_entry else {
        return Ok(result);
    };

    let asset_encode_flags = asset_entry[1];
    let asset_offset = read_u64_le(&asset_entry[8..16]);
    let asset_length = read_u64_le(&asset_entry[16..24]);

    // Assets section must be raw (encode_flags == 0).
    if asset_encode_flags != 0 {
        return Ok(result);
    }
    if asset_length == 0 {
        return Ok(result);
    }

    if asset_offset as usize > file_size - star_start {
        return Ok(result);
    }
    let assets_abs_start = star_start + asset_offset as usize;
    if asset_length as usize > file_size - assets_abs_start {
        return Ok(result);
    }
    if assets_abs_start
        .checked_add(4)
        .is_none_or(|v| v > file_size)
    {
        return Ok(result);
    }

    if f.seek(SeekFrom::Start(assets_abs_start as u64)).is_err() {
        return Ok(result);
    }

    let mut count_buf = [0u8; 4];
    if f.read_exact(&mut count_buf).is_err() {
        return Ok(result);
    }
    let count = read_u32_le(&count_buf);
    if count > 65536 {
        return Ok(result);
    }

    // Walk sub-entry headers; read only header bytes, skip data bodies.
    for _ in 0..count {
        let mut sub_hdr = [0u8; 6];
        if f.read_exact(&mut sub_hdr).is_err() {
            break;
        }

        let name_len = read_u16_le(&sub_hdr[0..2]) as usize;
        let data_len = read_u32_le(&sub_hdr[2..6]) as usize;

        let mut name = vec![0u8; name_len];
        if f.read_exact(&mut name).is_err() {
            break;
        }

        let Ok(pos) = f.stream_position() else {
            break;
        };
        let data_offset = pos as usize;

        // First 4 bytes of the compressed block = uncompressed size (lz4 prepend).
        let mut uncompressed_length: usize = 0;
        if data_len >= 4 {
            let mut sz_buf = [0u8; 4];
            if f.read_exact(&mut sz_buf).is_ok() {
                uncompressed_length = read_u32_le(&sz_buf) as usize;
                let _ = f.seek(SeekFrom::Current((data_len - 4) as i64));
            }
        } else if data_len > 0 {
            let _ = f.seek(SeekFrom::Current(data_len as i64));
        }

        result.push(AssetRecord {
            name,
            file_offset: data_offset,
            compressed_length: data_len,
            uncompressed_length,
        });
    }

    Ok(result)
}

/// Encode the asset index as a length-prefixed binary blob for the C++ shim.
///
/// Layout (all integers little-endian):
/// `u32 count`, then for each entry: `u32 name_len`, `name_len` name bytes,
/// `u64 file_offset`, `u64 compressed_length`, `u64 uncompressed_length`.
pub(crate) fn encode_asset_index(entries: &[AssetRecord]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for entry in entries {
        out.extend_from_slice(&(entry.name.len() as u32).to_le_bytes());
        out.extend_from_slice(&entry.name);
        out.extend_from_slice(&(entry.file_offset as u64).to_le_bytes());
        out.extend_from_slice(&(entry.compressed_length as u64).to_le_bytes());
        out.extend_from_slice(&(entry.uncompressed_length as u64).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_path(suffix: &str) -> std::path::PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "millennium-star-codec-test-{}-{}-{}.star",
            std::process::id(),
            id,
            suffix
        ))
    }

    struct TempStar {
        path: std::path::PathBuf,
    }

    impl Drop for TempStar {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn write_temp(data: &[u8]) -> TempStar {
        let path = temp_path("tmp");
        fs::write(&path, data).unwrap();
        TempStar { path }
    }

    fn parity_wrap(data: &[u8]) -> Vec<u8> {
        if data.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut rolling = STAR_PARITY_SEED;
        let mut idx: u32 = 0;
        let mut pos = 0usize;
        while pos < data.len() {
            let end = core::cmp::min(pos + STAR_STRIDE, data.len());
            let mut xor_check = 0u32;
            for &b in &data[pos..end] {
                xor_check ^= u32::from(b);
            }
            let roll = fnv1a_u32(rolling, xor_check);
            out.extend_from_slice(&data[pos..end]);
            out.extend_from_slice(&xor_check.to_le_bytes());
            out.extend_from_slice(&roll.to_le_bytes());
            out.extend_from_slice(&idx.to_le_bytes());
            rolling = roll;
            idx += 1;
            pos = end;
        }
        out
    }

    fn compress_literals(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        if data.is_empty() {
            return out;
        }
        let len = data.len();
        let code = if len < 15 { len } else { 15 };
        out.push((code as u8) << 4);
        if code == 15 {
            let mut rest = len - 15;
            while rest >= 255 {
                out.push(255);
                rest -= 255;
            }
            out.push(rest as u8);
        }
        out.extend_from_slice(data);
        out
    }

    fn sub_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (name, data) in entries {
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    fn build_star(sections: &[(u8, u8, u32, Vec<u8>)]) -> Vec<u8> {
        let table_size = sections.len() * STAR_ENTRY_SIZE;
        let data_start = STAR_HEADER_SIZE + table_size;
        let mut out = vec![0u8; data_start];
        out[0..4].copy_from_slice(&STAR_MAGIC);
        out[4] = FORMAT_VERSION;
        out[6] = sections.len() as u8;

        let mut offset = data_start;
        for (i, (id, flags, meta_flags, data)) in sections.iter().enumerate() {
            let entry = STAR_HEADER_SIZE + i * STAR_ENTRY_SIZE;
            out[entry] = *id;
            out[entry + 1] = *flags;
            out[entry + 4..entry + 8].copy_from_slice(&meta_flags.to_le_bytes());
            out[entry + 8..entry + 16].copy_from_slice(&(offset as u64).to_le_bytes());
            out[entry + 16..entry + 24].copy_from_slice(&(data.len() as u64).to_le_bytes());
            out.extend_from_slice(data);
            offset += data.len();
        }
        out
    }

    fn decode_sub_payload(plain: &[u8], flags: u8) -> Vec<u8> {
        if flags == 0 {
            return plain.to_vec();
        }
        let inner = if (flags & FLAG_COMPRESSED) != 0 {
            compress_literals(plain)
        } else {
            plain.to_vec()
        };
        let mut wrapped = parity_wrap(&inner);
        if (flags & FLAG_OBFUSCATED) != 0 {
            xor_decode(&mut wrapped);
        }
        wrapped
    }

    #[test]
    fn parity_strip_matches_encoder_and_reports_errors() {
        let plain: Vec<u8> = (0..150u32).map(|i| (i * 7) as u8).collect();
        let woven = parity_wrap(&plain);
        assert_eq!(strip_parity(&woven).unwrap(), plain);
        assert_eq!(strip_parity(&[]).unwrap(), Vec::<u8>::new());

        let mut bad_xor = woven.clone();
        bad_xor[64] ^= 0x01;
        let err = strip_parity(&bad_xor).unwrap_err();
        assert!(err.message().contains("parity xor mismatch at block 0"));

        let mut bad_index = woven.clone();
        let trailer = bad_index.len() - 12;
        bad_index[trailer + 8] ^= 0x01;
        let err = strip_parity(&bad_index).unwrap_err();
        assert!(
            err.message().contains("parity block reordered at block 1")
                || err.message().contains("parity block reordered")
        );

        let err = strip_parity(&[0u8; 5]).unwrap_err();
        assert!(err.message().contains("truncated parity stream at block 0"));
    }

    #[test]
    fn sub_entry_parsing_extracts_primary() {
        let table = sub_entries(&[
            ("dir/", b""),
            ("other.txt", b"ignored"),
            ("bundle.js", b"preferred"),
        ]);
        let entries = parse_sub_entries(&table).unwrap();
        assert_eq!(extract_primary_entry(&entries, b"bundle.js"), b"preferred");

        let table = sub_entries(&[
            ("dir/", b""),
            ("first.js", b"fallback"),
            ("bundle.js", b"later"),
        ]);
        let entries = parse_sub_entries(&table).unwrap();
        assert_eq!(extract_primary_entry(&entries, b"bundle.js"), b"later");

        let table = sub_entries(&[("dir/", b""), ("first.js", b"fallback")]);
        let entries = parse_sub_entries(&table).unwrap();
        assert_eq!(extract_primary_entry(&entries, b"bundle.js"), b"fallback");

        let table = sub_entries(&[("dir/", b""), ("", b"empty-name")]);
        let entries = parse_sub_entries(&table).unwrap();
        assert_eq!(
            extract_primary_entry(&entries, b"bundle.js"),
            Vec::<u8>::new()
        );

        assert!(parse_sub_entries(&[1, 2]).is_err());
        assert!(parse_sub_entries(&[0xFF, 0xFF, 0xFF, 0xFF]).is_err());
        let mut truncated = sub_entries(&[("bundle.js", b"data")]);
        truncated.truncate(truncated.len() - 1);
        assert!(parse_sub_entries(&truncated).is_err());
    }

    #[test]
    fn decode_section_supports_raw_parity_obfuscated_and_compressed() {
        let plain = sub_entries(&[("bundle.js", b"console.log('x');")]);
        for flags in [
            0u8,
            0x20,
            FLAG_OBFUSCATED,
            FLAG_COMPRESSED,
            FLAG_COMPRESSED | FLAG_OBFUSCATED,
        ] {
            let payload = decode_sub_payload(&plain, flags);
            let sec = Section {
                id: SEC_FRONTEND,
                encode_flags: flags,
                meta_flags: 0,
                offset: 0,
                length: payload.len() as u64,
            };
            assert_eq!(
                decode_section(&payload, 0, &sec).unwrap(),
                plain,
                "flags {flags:#x}"
            );
        }
    }

    #[test]
    fn reads_javascript_from_raw_compressed_sections_and_shim() {
        let frontend_js = b"console.log('frontend');";
        let webkit_js = b"console.log('webkit');";
        let frontend = sub_entries(&[("bundle.js", frontend_js)]);
        let webkit_plain = sub_entries(&[("bundle.js", webkit_js)]);
        let webkit_encoded = decode_sub_payload(&webkit_plain, FLAG_COMPRESSED | FLAG_OBFUSCATED);
        let star = build_star(&[
            (SEC_FRONTEND, 0, 0, frontend.clone()),
            (
                SEC_WEBKIT,
                FLAG_COMPRESSED | FLAG_OBFUSCATED,
                0,
                webkit_encoded,
            ),
        ]);
        let file = write_temp(&star);
        assert_eq!(
            read_javascript(&file.path, SEC_FRONTEND).unwrap(),
            frontend_js
        );
        assert_eq!(read_javascript(&file.path, SEC_WEBKIT).unwrap(), webkit_js);

        // Unknown required section causes bounded load to return empty.
        let bad_star = build_star(&[
            (SEC_FRONTEND, 0, 0, frontend.clone()),
            (0x7F, 0, META_FLAG_REQUIRED, b"unknown".to_vec()),
        ]);
        let bad_file = write_temp(&bad_star);
        assert_eq!(
            read_javascript(&bad_file.path, SEC_FRONTEND).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn asset_index_reads_entries_and_partial_truncated_table() {
        let mut icon = Vec::new();
        icon.extend_from_slice(&123u32.to_le_bytes());
        icon.extend_from_slice(&[1, 2, 3, 4]);
        let assets = sub_entries(&[("assets/icon.png", &icon), ("notes.txt", &[0, 0, 0, 0, 5])]);
        let star = build_star(&[(SEC_ASSETS, 0, 0, assets)]);
        let file = write_temp(&star);
        let entries = read_asset_index(&file.path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, b"assets/icon.png");
        assert_eq!(entries[0].compressed_length, 8);
        assert_eq!(entries[0].uncompressed_length, 123);
        assert_eq!(entries[1].name, b"notes.txt");
        assert_eq!(entries[1].uncompressed_length, 0);

        let encoded = encode_asset_index(&entries);
        assert_eq!(read_u32_le(&encoded[0..4]), 2);

        // Truncated table: first entry complete, second header/name and 4 data bytes present.
        let mut truncated = Vec::new();
        truncated.extend_from_slice(&3u32.to_le_bytes());
        truncated.extend_from_slice(&3u16.to_le_bytes());
        truncated.extend_from_slice(&6u32.to_le_bytes());
        truncated.extend_from_slice(b"one");
        truncated.extend_from_slice(&10u32.to_le_bytes());
        truncated.extend_from_slice(&[1, 2]);
        truncated.extend_from_slice(&5u16.to_le_bytes());
        truncated.extend_from_slice(&100u32.to_le_bytes());
        truncated.extend_from_slice(b"two!!");
        truncated.extend_from_slice(&20u32.to_le_bytes());
        truncated.extend_from_slice(&[3, 4, 5, 6]);
        let star = build_star(&[(SEC_ASSETS, 0, 0, truncated)]);
        let file = write_temp(&star);
        let partial = read_asset_index(&file.path).unwrap();
        assert_eq!(partial.len(), 2);
        assert_eq!(partial[0].name, b"one");
        assert_eq!(partial[0].uncompressed_length, 10);
        assert_eq!(partial[1].name, b"two!!");
        assert_eq!(partial[1].compressed_length, 100);
        assert_eq!(partial[1].uncompressed_length, 20);
    }

    #[test]
    fn asset_index_rejects_compressed_and_bogus_counts() {
        let assets = sub_entries(&[("a", b"1234")]);
        let compressed = build_star(&[(SEC_ASSETS, FLAG_COMPRESSED, 0, assets.clone())]);
        let file = write_temp(&compressed);
        assert!(read_asset_index(&file.path).unwrap().is_empty());

        let mut bogus = Vec::new();
        bogus.extend_from_slice(&65537u32.to_le_bytes());
        let star = build_star(&[(SEC_ASSETS, 0, 0, bogus)]);
        let file = write_temp(&star);
        assert!(read_asset_index(&file.path).unwrap().is_empty());
    }
}
