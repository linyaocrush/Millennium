//! Shared listener callback typedefs bridging C++ `std::function` holders into
//! Rust-owned listener registries.
//!
//! The C++ facade allocates a holder with an intrusive reference count of 1,
//! transfers that reference to `add_listener`, and supplies retain/release
//! trampolines. `remove_listener` releases the stored reference; `notify`
//! retains a snapshot before invoking callbacks outside locks.

/// Increment the C++ listener holder's intrusive reference count.
pub type MepListenerRetainFn = unsafe extern "C" fn(userdata: *mut core::ffi::c_void);
/// Decrement the C++ listener holder's intrusive reference count, freeing at 0.
pub type MepListenerReleaseFn = unsafe extern "C" fn(userdata: *mut core::ffi::c_void);
