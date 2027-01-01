//! Rust MEP socket server: AF_UNIX listener, per-connection workers, frame
//! reading/writing and MessagePack request/response envelope handling.
//!
//! The C++ facade in `src/mep/mep_server.cc` keeps the `mep::router` and the
//! per-connection `client_context` subscriptions; Rust owns the sockets,
//! threads, frame validation and wire codec, and calls back into C++ for
//! dispatch and connection-close notifications.

use crate::sys;
use core::ffi::{c_char, c_void};
use std::collections::HashSet;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const MAX_MESSAGE_SIZE: u32 = 4u32 * 1024u32 * 1024u32;

/// Synchronously send a complete response payload produced by the C++ dispatch
/// callback. The payload is borrowed only for the emit call and is not retained.
pub type MepEmitFn = unsafe extern "C" fn(ctx: *mut c_void, data: *const u8, len: usize);

/// Dispatch one decoded request to the C++ router.
///
/// `conn` is an opaque connection handle valid for the call; the callback may
/// retain it with [`m_mep_conn_retain`] if it wants to send frames later.
/// `emit` must be called once with a complete MessagePack response payload.
/// Return non-zero to ask the server to close the connection after writing the
/// response (used for malformed parameter payloads).
pub type MepDispatchFn = Option<
    unsafe extern "C" fn(
        userdata: *mut c_void,
        conn: *const c_void,
        id: *const u8,
        id_len: usize,
        method: *const u8,
        method_len: usize,
        params_mp: *const u8,
        params_len: usize,
        emit: MepEmitFn,
        emit_ctx: *mut c_void,
    ) -> i32,
>;

/// Notified after a connection's reader loop has exited and its socket closed.
pub type MepConnClosedFn = Option<unsafe extern "C" fn(userdata: *mut c_void, conn: *const c_void)>;

/// Restrict the listening endpoint to the current user (chmod 0600 / DACL).
pub type MepRestrictFn = Option<unsafe extern "C" fn(path: *const u8, path_len: usize) -> bool>;

/// Return whether the connected peer socket belongs to the current user.
pub type MepPeerOkFn = Option<unsafe extern "C" fn(fd: usize) -> bool>;

#[derive(Clone, Copy)]
struct UserData(*mut c_void);
// The raw pointer is only passed back to the C++ callbacks that supplied it.
unsafe impl Send for UserData {}
unsafe impl Sync for UserData {}

struct State {
    running: AtomicBool,
    dispatch: MepDispatchFn,
    conn_closed: MepConnClosedFn,
    restrict: MepRestrictFn,
    peer_ok: MepPeerOkFn,
    userdata: UserData,
    active_fds: Mutex<HashSet<usize>>,
}

struct MepServer {
    state: Arc<State>,
    socket_path: Vec<u8>,
    socket_fd: AtomicUsize,
    accept_thread: Mutex<Option<JoinHandle<()>>>,
    workers: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

struct Connection {
    fd: usize,
    closed: AtomicBool,
    write_lock: Mutex<()>,
}

impl Connection {
    fn new(fd: usize) -> Self {
        Self {
            fd,
            closed: AtomicBool::new(false),
            write_lock: Mutex::new(()),
        }
    }

    fn send_payload(&self, payload: &[u8]) -> bool {
        if self.closed.load(Ordering::Acquire) || payload.len() > u32::MAX as usize {
            return false;
        }
        let _guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        let header = (payload.len() as u32).to_le_bytes();
        sys::send_all(self.fd, &header) && sys::send_all(self.fd, payload)
    }

    fn close(&self) {
        let _guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.closed.swap(true, Ordering::AcqRel) {
            sys::shutdown(self.fd);
            sys::close_fd(self.fd);
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

fn write_err(err_buf: *mut c_char, err_cap: usize, message: &str) {
    // SAFETY: caller-provided error buffer contract.
    unsafe { m_ffi::write_err(err_buf, err_cap, message) };
}

unsafe fn server_ref<'a>(handle: *mut c_void) -> Option<&'a MepServer> {
    if handle.is_null() {
        None
    } else {
        // SAFETY: handles are created by `m_mep_server_create` and not freed
        // until `m_mep_server_destroy`.
        Some(unsafe { &*(handle as *const MepServer) })
    }
}

/// Create a new MEP server instance.
///
/// Returns an opaque handle, or null on allocation/argument failure with a
/// message in `err_buf`.
///
/// # Safety
///
/// `socket_path` must point to `socket_path_len` readable bytes (may be null
/// only when the length is zero). Callbacks must remain valid for the server's
/// lifetime.
#[no_mangle]
pub unsafe extern "C" fn m_mep_server_create(
    dispatch: MepDispatchFn,
    conn_closed: MepConnClosedFn,
    restrict_owner: MepRestrictFn,
    peer_is_same_user: MepPeerOkFn,
    userdata: *mut c_void,
    socket_path: *const u8,
    socket_path_len: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut c_void {
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| -> Option<*mut c_void> {
        let path = if socket_path_len == 0 {
            Vec::new()
        } else if socket_path.is_null() {
            write_err(err_buf, err_cap, "mep: socket path pointer is null");
            return None;
        } else {
            // SAFETY: pointer/length contract documented on the function.
            unsafe { core::slice::from_raw_parts(socket_path, socket_path_len) }.to_vec()
        };
        let (Some(dispatch), Some(conn_closed), Some(restrict), Some(peer_ok)) =
            (dispatch, conn_closed, restrict_owner, peer_is_same_user)
        else {
            write_err(err_buf, err_cap, "mep: missing server callback");
            return None;
        };
        let state = Arc::new(State {
            running: AtomicBool::new(false),
            dispatch: Some(dispatch),
            conn_closed: Some(conn_closed),
            restrict: Some(restrict),
            peer_ok: Some(peer_ok),
            userdata: UserData(userdata),
            active_fds: Mutex::new(HashSet::new()),
        });
        let server = Box::new(MepServer {
            state,
            socket_path: path,
            socket_fd: AtomicUsize::new(sys::INVALID_FD),
            accept_thread: Mutex::new(None),
            workers: Arc::new(Mutex::new(Vec::new())),
        });
        Some(Box::into_raw(server) as *mut c_void)
    }));
    match result {
        Ok(Some(handle)) => handle,
        Ok(None) => core::ptr::null_mut(),
        Err(_) => {
            write_err(err_buf, err_cap, "panic: failed to create MEP server");
            core::ptr::null_mut()
        }
    }
}

enum StartError {
    System(i32, String),
    Restrict(String),
}

impl From<(i32, String)> for StartError {
    fn from(value: (i32, String)) -> Self {
        StartError::System(value.0, value.1)
    }
}

fn start_inner(server: &MepServer) -> Result<(), StartError> {
    sys::startup()?;
    sys::remove_path(&server.socket_path);

    let fd = match sys::create_socket() {
        Ok(fd) => fd,
        Err(err) => {
            sys::cleanup();
            return Err(err.into());
        }
    };
    if let Err(err) = sys::bind(fd, &server.socket_path) {
        sys::close_fd(fd);
        sys::cleanup();
        return Err(err.into());
    }
    // SAFETY: the restrict callback is a process function pointer supplied via create.
    if !unsafe {
        (server.state.restrict.expect("restrict callback"))(
            server.socket_path.as_ptr(),
            server.socket_path.len(),
        )
    } {
        sys::close_fd(fd);
        sys::remove_path(&server.socket_path);
        sys::cleanup();
        return Err(StartError::Restrict(
            "mep: failed to restrict socket permissions".into(),
        ));
    }
    if let Err(err) = sys::listen(fd) {
        sys::close_fd(fd);
        sys::remove_path(&server.socket_path);
        sys::cleanup();
        return Err(err.into());
    }
    server.socket_fd.store(fd, Ordering::Release);

    let state = server.state.clone();
    let workers = server.workers.clone();
    let path = server.socket_path.clone();
    let spawned = thread::Builder::new()
        .name("mep-accept".into())
        .spawn(move || accept_loop(state, fd, path, workers));
    match spawned {
        Ok(handle) => {
            *server
                .accept_thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handle);
            Ok(())
        }
        Err(err) => {
            let fd = server.socket_fd.swap(sys::INVALID_FD, Ordering::AcqRel);
            if fd != sys::INVALID_FD {
                sys::close_fd(fd);
            }
            sys::remove_path(&server.socket_path);
            sys::cleanup();
            Err(StartError::System(
                err.raw_os_error().unwrap_or(0),
                format!("mep: failed to spawn accept thread: {err}"),
            ))
        }
    }
}

/// Start the server. Returns `0` on success (or when already running).
///
/// On a system error returns `-1` with `out_error_code` set to the OS error
/// code; on a socket permission restriction failure returns `-2`.
///
/// # Safety
///
/// `handle` must be a handle returned by [`m_mep_server_create`].
#[no_mangle]
pub unsafe extern "C" fn m_mep_server_start(
    handle: *mut c_void,
    out_error_code: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    // SAFETY: handle validity is the caller's contract.
    let Some(server) = (unsafe { server_ref(handle) }) else {
        write_err(err_buf, err_cap, "mep: invalid server handle");
        return -1;
    };
    if server.state.running.load(Ordering::Acquire) {
        return 0;
    }
    if server
        .state
        .running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return 0;
    }

    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| start_inner(server)));
    match outcome {
        Ok(Ok(())) => 0,
        Ok(Err(StartError::System(code, message))) => {
            server.state.running.store(false, Ordering::Release);
            if !out_error_code.is_null() {
                // SAFETY: caller-provided writable pointer.
                unsafe { *out_error_code = code };
            }
            write_err(err_buf, err_cap, &message);
            -1
        }
        Ok(Err(StartError::Restrict(message))) => {
            server.state.running.store(false, Ordering::Release);
            write_err(err_buf, err_cap, &message);
            -2
        }
        Err(_) => {
            server.state.running.store(false, Ordering::Release);
            write_err(err_buf, err_cap, "panic: failed to start MEP server");
            -1
        }
    }
}

/// Stop the server, wake and join all threads, and remove the socket file.
///
/// # Safety
///
/// `handle` must be a valid handle returned by [`m_mep_server_create`].
#[no_mangle]
pub unsafe extern "C" fn m_mep_server_stop(handle: *mut c_void) {
    // SAFETY: handle validity is the caller's contract.
    let Some(server) = (unsafe { server_ref(handle) }) else {
        return;
    };
    stop_inner(server);
}

fn stop_inner(server: &MepServer) {
    if !server.state.running.swap(false, Ordering::AcqRel) {
        return;
    }

    // Wake a thread blocked in accept() with a throwaway connection.
    sys::wake_connect(&server.socket_path);

    if let Some(handle) = server
        .accept_thread
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        let _ = handle.join();
    }

    let fd = server.socket_fd.swap(sys::INVALID_FD, Ordering::AcqRel);
    if fd != sys::INVALID_FD {
        sys::shutdown(fd);
        sys::close_fd(fd);
    }
    sys::remove_path(&server.socket_path);

    // Shutdown active client sockets so any worker blocked in recv() returns.
    let active: Vec<usize> = {
        let guard = server
            .state
            .active_fds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.iter().copied().collect()
    };
    for client_fd in active {
        sys::shutdown(client_fd);
    }

    let workers: Vec<JoinHandle<()>> = {
        let mut guard = server
            .workers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.drain(..).collect()
    };
    for worker in workers {
        let _ = worker.join();
    }

    sys::cleanup();
}

/// Return whether the server is running.
///
/// # Safety
///
/// `handle` must be a valid handle returned by [`m_mep_server_create`].
#[no_mangle]
pub unsafe extern "C" fn m_mep_server_is_running(handle: *mut c_void) -> u8 {
    // SAFETY: handle validity is the caller's contract.
    match unsafe { server_ref(handle) } {
        Some(server) => u8::from(server.state.running.load(Ordering::Acquire)),
        None => 0,
    }
}

/// Stop (if running) and free a server created by [`m_mep_server_create`].
///
/// # Safety
///
/// `handle` must be null or an unfreed handle returned by
/// [`m_mep_server_create`].
#[no_mangle]
pub unsafe extern "C" fn m_mep_server_destroy(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: handle was created by Box::into_raw in create.
    let server = unsafe { Box::from_raw(handle as *mut MepServer) };
    stop_inner(&server);
    drop(server);
}

/// Add a strong reference to a connection handle passed to the dispatch
/// callback. Must be balanced by [`m_mep_conn_release`].
///
/// # Safety
///
/// `conn` must be a connection handle received in the dispatch callback that
/// is still retained by the server or a previously retained reference.
#[no_mangle]
pub unsafe extern "C" fn m_mep_conn_retain(conn: *const c_void) {
    if !conn.is_null() {
        // SAFETY: handle points to a live Arc<Connection>.
        unsafe { Arc::increment_strong_count(conn as *const Connection) };
    }
}

/// Release a strong reference acquired with [`m_mep_conn_retain`].
///
/// # Safety
///
/// `conn` must have a matching outstanding retain.
#[no_mangle]
pub unsafe extern "C" fn m_mep_conn_release(conn: *const c_void) {
    if !conn.is_null() {
        // SAFETY: handle has a matching retain.
        unsafe { Arc::decrement_strong_count(conn as *const Connection) };
    }
}

/// Send a complete payload as one MEP frame on a connection.
///
/// Returns `1` when the frame was written, `0` after the connection closed or
/// on a write failure.
///
/// # Safety
///
/// `conn` must be a valid retained connection handle. `data` must point to
/// `len` readable bytes (may be null when `len == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_mep_conn_send_payload(
    conn: *const c_void,
    data: *const u8,
    len: usize,
) -> u8 {
    if conn.is_null() {
        return 0;
    }
    if len > 0 && data.is_null() {
        return 0;
    }
    // SAFETY: contract documented above.
    let payload = if len == 0 {
        &[][..]
    } else {
        unsafe { core::slice::from_raw_parts(data, len) }
    };
    // SAFETY: conn points to a live Arc<Connection>.
    let connection = unsafe { &*(conn as *const Connection) };
    u8::from(connection.send_payload(payload))
}

fn accept_loop(
    state: Arc<State>,
    server_fd: usize,
    socket_path: Vec<u8>,
    workers: Arc<Mutex<Vec<JoinHandle<()>>>>,
) {
    let _ = socket_path;
    while state.running.load(Ordering::Acquire) {
        let client_fd = sys::accept(server_fd);
        if client_fd == sys::INVALID_FD {
            if !state.running.load(Ordering::Acquire) {
                break;
            }
            continue;
        }
        if !state.running.load(Ordering::Acquire) {
            // Wake-up connection used to unblock accept() during stop().
            sys::close_fd(client_fd);
            break;
        }
        // SAFETY: the peer callback is supplied for the server lifetime.
        let peer_ok = state.peer_ok.expect("peer callback");
        if !unsafe { peer_ok(client_fd) } {
            sys::close_fd(client_fd);
            continue;
        }
        sys::set_noinherit(client_fd);

        {
            let mut guard = state
                .active_fds
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.insert(client_fd);
        }
        let connection = Arc::new(Connection::new(client_fd));
        let thread_connection = connection.clone();
        let thread_state = state.clone();
        let spawned = thread::Builder::new()
            .name("mep-client".into())
            .spawn(move || handle_client(thread_connection, thread_state));
        match spawned {
            Ok(handle) => {
                let mut guard = workers
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                reap_finished_workers(&mut guard);
                guard.push(handle);
            }
            Err(_) => {
                connection.close();
                let mut guard = state
                    .active_fds
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.remove(&client_fd);
            }
        }
    }
}

fn reap_finished_workers(workers: &mut Vec<JoinHandle<()>>) {
    let mut index = 0;
    while index < workers.len() {
        if workers[index].is_finished() {
            let _ = workers.swap_remove(index).join();
        } else {
            index += 1;
        }
    }
}

fn error_response_payload(message: &str) -> Vec<u8> {
    // response_t::err("", message) -> result is JSON null (msgpack 0xC0).
    mep_json::encode_response_msgpack(b"", &[0xC0], message.as_bytes(), true).unwrap_or_default()
}

fn read_frame(fd: usize, payload: &mut Vec<u8>) -> bool {
    let mut header = [0u8; 4];
    if !sys::recv_all(fd, &mut header) {
        return false;
    }
    let length = u32::from_le_bytes(header);
    if length == 0 || length > MAX_MESSAGE_SIZE {
        return false;
    }
    payload.resize(length as usize, 0);
    sys::recv_all(fd, payload)
}

struct ResponseSink<'a> {
    connection: &'a Connection,
    emitted: bool,
    written: bool,
}

unsafe extern "C" fn send_emit(ctx: *mut c_void, data: *const u8, len: usize) {
    if ctx.is_null() || data.is_null() || len == 0 {
        return;
    }
    // SAFETY: ctx points to the worker's stack sink for this dispatch.
    let sink = unsafe { &mut *ctx.cast::<ResponseSink<'_>>() };
    if sink.emitted {
        return;
    }
    // SAFETY: C++ callback passes a valid data/len pair.
    let slice = unsafe { core::slice::from_raw_parts(data, len) };
    sink.emitted = true;
    sink.written = sink.connection.send_payload(slice);
}

fn handle_client(connection: Arc<Connection>, state: Arc<State>) {
    let conn_handle = Arc::as_ptr(&connection) as *const c_void;
    let mut payload = Vec::new();

    while state.running.load(Ordering::Acquire) {
        if !read_frame(connection.fd, &mut payload) {
            break;
        }

        let request = match mep_json::decode_request_msgpack_view(&payload) {
            Err(_) => {
                let response = error_response_payload("invalid msgpack");
                let _ = connection.send_payload(&response);
                break;
            }
            Ok(None) => {
                let response = error_response_payload("malformed request");
                let _ = connection.send_payload(&response);
                break;
            }
            Ok(Some(parts)) => parts,
        };

        let mut sink = ResponseSink {
            connection: &connection,
            emitted: false,
            written: false,
        };
        let close_after = {
            let emit_ctx = (&mut sink as *mut ResponseSink<'_>).cast();
            // SAFETY: dispatch callback and userdata are valid for server lifetime.
            let dispatch = state.dispatch.expect("dispatch callback");
            let code = unsafe {
                dispatch(
                    state.userdata.0,
                    conn_handle,
                    request.id.as_ptr(),
                    request.id.len(),
                    request.method.as_ptr(),
                    request.method.len(),
                    request.params.as_ptr(),
                    request.params.len(),
                    send_emit,
                    emit_ctx,
                )
            };
            code != 0
        };
        if !sink.emitted {
            let response = error_response_payload("internal error");
            sink.written = connection.send_payload(&response);
        }
        if !sink.written || close_after {
            break;
        }
    }

    connection.close();
    {
        let mut guard = state
            .active_fds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.remove(&connection.fd);
    }
    // SAFETY: connection handle is still alive because `connection` is live.
    let conn_closed = state.conn_closed.expect("conn closed callback");
    unsafe { conn_closed(state.userdata.0, conn_handle) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_sink_accepts_only_one_complete_nonempty_emit() {
        let connection = Connection {
            fd: sys::INVALID_FD,
            closed: AtomicBool::new(true),
            write_lock: Mutex::new(()),
        };
        let mut sink = ResponseSink {
            connection: &connection,
            emitted: false,
            written: false,
        };
        let ctx = (&mut sink as *mut ResponseSink<'_>).cast();
        unsafe { send_emit(ctx, core::ptr::null(), 0) };
        assert!(!sink.emitted);
        unsafe { send_emit(ctx, b"payload".as_ptr(), 7) };
        assert!(sink.emitted);
        assert!(!sink.written);
        sink.written = true;
        unsafe { send_emit(ctx, b"duplicate".as_ptr(), 9) };
        assert!(
            sink.written,
            "a second emit must not overwrite the first outcome"
        );
    }

    #[test]
    fn finished_workers_are_reaped_without_waiting_for_active_clients() {
        let finished = thread::spawn(|| {});
        while !finished.is_finished() {
            thread::yield_now();
        }
        let (send, receive) = std::sync::mpsc::channel();
        let active = thread::spawn(move || receive.recv().unwrap());
        let mut workers = vec![finished, active];
        reap_finished_workers(&mut workers);
        assert_eq!(workers.len(), 1);
        assert!(!workers[0].is_finished());
        send.send(()).unwrap();
        workers.pop().unwrap().join().unwrap();
    }
}
