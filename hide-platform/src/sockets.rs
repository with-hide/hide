//! Ending a TCP stream from another thread than the one using it.
//!
//! `TcpStream::shutdown` ends the stream for later calls on every system,
//! and on macOS and Linux it also wakes a read or a write another thread is
//! blocked in. On Windows it does not: a `recv` waiting for a silent peer, or
//! a `send` waiting for a peer that stopped reading, sleeps on until the peer
//! acts or its own timeout runs out (with-hide/hide#2655). [`abort`] is the
//! one call that ends both on all three, and `tests/it/sockets.rs` checks it
//! on each.

use std::net::{Shutdown, TcpStream};

/// Ends `socket` both ways: a read blocked on it returns an end or an error, a
/// write blocked on it fails, and so does every later one. Its peer reads the
/// end after the bytes already sent. A socket that already ended is left as it
/// is.
///
/// Threads that end one another's calls share the handle the stream was
/// connected with (an `Arc`), not a `try_clone` of it: on Windows a clone made
/// right after `connect_timeout` can answer for ever that the stream is not
/// connected (rust-lang/rust#163997), and then only the calls blocked at this
/// moment end, not a later one.
pub fn abort(socket: &TcpStream) {
    // The stream is shut before anything is woken, so a call that was about
    // to block fails at once instead of sleeping past the wake.
    let _ = socket.shutdown(Shutdown::Both);
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::IO::CancelIoEx;

        // SAFETY: the socket is open while it is borrowed, a socket is a
        // handle, and a null overlapped pointer cancels every request
        // pending on it, a blocked `recv` or `send` of another thread
        // included; with none pending the call changes nothing.
        let _ = unsafe { CancelIoEx(socket.as_raw_socket() as HANDLE, std::ptr::null()) };
    }
}
