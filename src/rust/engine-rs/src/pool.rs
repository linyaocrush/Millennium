//! Rust implementation of `thread_pool`: a fixed set of worker threads pulling
//! arbitrary C++ callbacks from a FIFO queue.

use crate::guard_default;
use core::ffi::c_void;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

/// Task callback invoked on a worker thread.
pub type MThreadPoolTaskFn = unsafe extern "C" fn(userdata: *mut c_void);
/// Release callback that destroys the task holder (possibly without running it).
pub type MThreadPoolReleaseFn = unsafe extern "C" fn(userdata: *mut c_void);

struct Task {
    invoke: MThreadPoolTaskFn,
    release: MThreadPoolReleaseFn,
    userdata: *mut c_void,
}

// The userdata pointer is owned by the C++ task holder until released.
unsafe impl Send for Task {}

impl Drop for Task {
    fn drop(&mut self) {
        // SAFETY: `release` matches the transferred holder reference.
        unsafe { (self.release)(self.userdata) };
    }
}

struct PoolState {
    queue: VecDeque<Task>,
    stop: bool,
}

struct Shared {
    state: Mutex<PoolState>,
    cv: Condvar,
}

struct Pool {
    shared: Arc<Shared>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    shutdown_called: AtomicBool,
}

fn worker_loop(shared: Arc<Shared>) {
    loop {
        let task = {
            let mut guard = shared
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            loop {
                if let Some(task) = guard.queue.pop_front() {
                    break Some(task);
                }
                if guard.stop {
                    break None;
                }
                guard = shared
                    .cv
                    .wait(guard)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        let Some(task) = task else {
            break;
        };
        // SAFETY: the holder is valid until its release callback runs on drop.
        unsafe { (task.invoke)(task.userdata) };
        drop(task);
    }
}

fn shutdown_inner(pool: &Pool) {
    if pool.shutdown_called.swap(true, Ordering::AcqRel) {
        return;
    }
    {
        let mut guard = pool
            .shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.stop = true;
        while let Some(task) = guard.queue.pop_front() {
            drop(task);
        }
    }
    pool.shared.cv.notify_all();
    let handles: Vec<JoinHandle<()>> = {
        let mut guard = pool
            .workers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.drain(..).collect()
    };
    for handle in handles {
        let _ = handle.join();
    }
}

/// Create a thread pool with `thread_count` workers. Returns null if any
/// worker thread could not be spawned.
#[no_mangle]
pub extern "C" fn m_thread_pool_create(thread_count: usize) -> *mut c_void {
    guard_default(core::ptr::null_mut(), || {
        let shared = Arc::new(Shared {
            state: Mutex::new(PoolState {
                queue: VecDeque::new(),
                stop: false,
            }),
            cv: Condvar::new(),
        });
        let mut workers = Vec::new();
        for index in 0..thread_count {
            let state = shared.clone();
            match thread::Builder::new()
                .name(format!("millennium-pool-{index}"))
                .spawn(move || worker_loop(state))
            {
                Ok(handle) => workers.push(handle),
                Err(_) => {
                    {
                        let mut guard = shared
                            .state
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.stop = true;
                        while let Some(task) = guard.queue.pop_front() {
                            drop(task);
                        }
                    }
                    shared.cv.notify_all();
                    for handle in workers {
                        let _ = handle.join();
                    }
                    return core::ptr::null_mut();
                }
            }
        }
        let pool = Box::new(Pool {
            shared,
            workers: Mutex::new(workers),
            shutdown_called: AtomicBool::new(false),
        });
        Box::into_raw(pool) as *mut c_void
    })
}

/// Enqueue a task. Ownership of one holder reference is transferred to the
/// pool; it is released when the task completes or is discarded.
///
/// # Safety
///
/// `handle` must be a valid pool handle. Callback/userdata must stay valid
/// until `release` is invoked.
#[no_mangle]
pub unsafe extern "C" fn m_thread_pool_enqueue(
    handle: *mut c_void,
    invoke: MThreadPoolTaskFn,
    release: MThreadPoolReleaseFn,
    userdata: *mut c_void,
) -> i32 {
    guard_default(-1, || {
        let task = Task {
            invoke,
            release,
            userdata,
        };
        if handle.is_null() {
            drop(task);
            return 0;
        }
        // SAFETY: handle was returned by m_thread_pool_create.
        let pool = unsafe { &*(handle as *const Pool) };
        let queued = {
            let mut guard = pool
                .shared
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.stop {
                None
            } else {
                guard.queue.push_back(task);
                Some(true)
            }
        };
        match queued {
            Some(_) => {
                pool.shared.cv.notify_one();
                0
            }
            None => {
                // `task` was moved into the queue only on the success branch;
                // when stopped it is dropped here, invoking `release`.
                0
            }
        }
    })
}

/// Shut down the pool: stop accepting tasks, discard queued tasks and join
/// all workers. Idempotent.
///
/// # Safety
///
/// `handle` must be a valid pool handle.
#[no_mangle]
pub unsafe extern "C" fn m_thread_pool_shutdown(handle: *mut c_void) {
    guard_default((), || {
        if handle.is_null() {
            return;
        }
        // SAFETY: handle was returned by m_thread_pool_create.
        let pool = unsafe { &*(handle as *const Pool) };
        shutdown_inner(pool);
    })
}

/// Shut down (if needed) and free a pool.
///
/// # Safety
///
/// `handle` must be null or an unfreed pointer from m_thread_pool_create.
#[no_mangle]
pub unsafe extern "C" fn m_thread_pool_destroy(handle: *mut c_void) {
    guard_default((), || {
        if handle.is_null() {
            return;
        }
        // SAFETY: handle was created by Box::into_raw in create.
        let pool = unsafe { Box::from_raw(handle as *mut Pool) };
        shutdown_inner(&pool);
        drop(pool);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    static RAN: AtomicUsize = AtomicUsize::new(0);
    static RELEASED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn increment(_userdata: *mut c_void) {
        RAN.fetch_add(1, Ordering::SeqCst);
    }

    unsafe extern "C" fn count_release(_userdata: *mut c_void) {
        RELEASED.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn runs_all_queued_tasks_and_discards_after_shutdown() {
        RAN.store(0, Ordering::SeqCst);
        RELEASED.store(0, Ordering::SeqCst);
        let handle = m_thread_pool_create(2);
        assert!(!handle.is_null());
        for _ in 0..32 {
            assert_eq!(
                unsafe {
                    m_thread_pool_enqueue(handle, increment, count_release, core::ptr::null_mut())
                },
                0
            );
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while (RAN.load(Ordering::SeqCst) < 32 || RELEASED.load(Ordering::SeqCst) < 32)
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(RAN.load(Ordering::SeqCst), 32);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 32);

        unsafe { m_thread_pool_shutdown(handle) };
        unsafe { m_thread_pool_enqueue(handle, increment, count_release, core::ptr::null_mut()) };
        assert_eq!(RAN.load(Ordering::SeqCst), 32);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 33);
        unsafe { m_thread_pool_destroy(handle) };
    }

    #[test]
    fn null_handle_releases_task() {
        RELEASED.store(0, Ordering::SeqCst);
        let status = unsafe {
            m_thread_pool_enqueue(
                core::ptr::null_mut(),
                increment,
                count_release,
                core::ptr::null_mut(),
            )
        };
        assert_eq!(status, 0);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
    }
}
