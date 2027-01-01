//! Render saved theme colors without serializing their JSON container.

use core::ffi::c_char;
use m_ffi::MError;

/// A borrowed saved color. Entries are emitted in caller order.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MThemeColorEntry {
    pub name_data: *const u8,
    pub name_len: usize,
    pub value_data: *const u8,
    pub value_len: usize,
}

unsafe fn color_bytes<'a>(data: *const u8, len: usize) -> Result<&'a [u8], MError> {
    if len == 0 {
        Ok(&[])
    } else if data.is_null() {
        Err(MError::invalid_input("null theme color text"))
    } else {
        // SAFETY: the FFI caller guarantees non-null inputs are readable.
        Ok(unsafe { core::slice::from_raw_parts(data, len) })
    }
}

/// Render the RootColors CSS from borrowed string entries. Empty values are
/// ignored; names and values are copied verbatim, including embedded NULs.
/// Release the returned buffer with `m_engine_free`.
///
/// # Safety
/// `entries` is readable for `count` entries, and each nonempty text slice is
/// readable for its stated length until return. Outputs and the optional error
/// buffer are writable. No input pointers are retained.
#[no_mangle]
pub unsafe extern "C" fn m_theme_colors_css(
    entries: *const MThemeColorEntry,
    count: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    unsafe {
        m_ffi::guard_ffi(err_buf, err_cap, || {
            if !out_data.is_null() {
                *out_data = core::ptr::null_mut();
            }
            if !out_len.is_null() {
                *out_len = 0;
            }
            if out_data.is_null() || out_len.is_null() || (entries.is_null() && count != 0) {
                return Err(MError::invalid_input(
                    "invalid theme color entries or outputs",
                ));
            }
            let entries = if count == 0 {
                &[][..]
            } else {
                core::slice::from_raw_parts(entries, count)
            };
            let mut length = b":root {}".len();
            for entry in entries.iter().filter(|entry| entry.value_len != 0) {
                color_bytes(entry.name_data, entry.name_len)?;
                color_bytes(entry.value_data, entry.value_len)?;
                length = length
                    .checked_add(entry.name_len)
                    .and_then(|length| length.checked_add(entry.value_len))
                    .and_then(|length| length.checked_add(3))
                    .ok_or_else(|| MError::invalid_input("theme color output too large"))?;
            }
            let mut output = Vec::new();
            output
                .try_reserve_exact(length)
                .map_err(|_| MError::nomem("theme color allocation failed"))?;
            output.extend_from_slice(b":root {");
            for entry in entries.iter().filter(|entry| entry.value_len != 0) {
                output.extend_from_slice(color_bytes(entry.name_data, entry.name_len)?);
                output.extend_from_slice(b": ");
                output.extend_from_slice(color_bytes(entry.value_data, entry.value_len)?);
                output.push(b';');
            }
            output.push(b'}');
            m_ffi::write_output(output, out_data, out_len);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &[u8], value: &[u8]) -> MThemeColorEntry {
        MThemeColorEntry {
            name_data: name.as_ptr(),
            name_len: name.len(),
            value_data: value.as_ptr(),
            value_len: value.len(),
        }
    }

    fn render(entries: &[MThemeColorEntry]) -> Vec<u8> {
        let mut output = core::ptr::null_mut();
        let mut length = 0;
        assert_eq!(
            unsafe {
                m_theme_colors_css(
                    entries.as_ptr(),
                    entries.len(),
                    &mut output,
                    &mut length,
                    core::ptr::null_mut(),
                    0,
                )
            },
            m_ffi::M_OK
        );
        let result = unsafe { core::slice::from_raw_parts(output, length) }.to_vec();
        unsafe { crate::m_engine_free(output.cast(), length) };
        result
    }

    #[test]
    fn preserves_order_and_verbatim_bytes_while_skipping_empty_values() {
        assert_eq!(render(&[]), b":root {}");
        assert_eq!(
            render(&[
                entry(b"--z", b"rgb(1, 2, 3)"),
                entry(b"--empty", b""),
                entry(b"--a", b"#aabbcc"),
                entry(b"--nul\0name", b"value\0text;\"\\"),
                entry(b"", b" "),
            ]),
            b":root {--z: rgb(1, 2, 3);--a: #aabbcc;--nul\0name: value\0text;\"\\;:  ;}"
        );
    }

    #[test]
    fn ffi_rejects_invalid_pointers_and_clears_outputs() {
        let mut output = core::ptr::dangling_mut();
        let mut length = 123;
        let mut error = [0i8; 64];
        assert_eq!(
            unsafe {
                m_theme_colors_css(
                    core::ptr::null(),
                    1,
                    &mut output,
                    &mut length,
                    error.as_mut_ptr(),
                    error.len(),
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert!(output.is_null());
        assert_eq!(length, 0);
        assert_ne!(error[0], 0);
        let invalid = MThemeColorEntry {
            value_data: core::ptr::null(),
            value_len: 1,
            ..entry(b"--x", b"")
        };
        assert_eq!(
            unsafe {
                m_theme_colors_css(
                    &invalid,
                    1,
                    &mut output,
                    &mut length,
                    core::ptr::null_mut(),
                    0,
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert!(output.is_null());
        assert_eq!(length, 0);
        assert_eq!(
            unsafe {
                m_theme_colors_css(
                    core::ptr::null(),
                    0,
                    core::ptr::null_mut(),
                    &mut length,
                    core::ptr::null_mut(),
                    0,
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
    }
}
