//! The terminal: cbreak mode, its size, waiting for input, and Ctrl-C.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

static RESIZED: AtomicBool = AtomicBool::new(false);
extern "C" fn on_resize(_: libc::c_int) {
    RESIZED.store(true, Ordering::Relaxed);
}
pub fn resized() -> bool {
    RESIZED.swap(false, Ordering::Relaxed)
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

/// Has Ctrl-C (or a request to stop) come in?
pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// Catch Ctrl-C, hang-ups and requests to stop, so the terminal can be put
/// back as it was before we go.
pub fn catch_signals() {
    // SAFETY: the resize handler only stores to a lock-free atomic.
    unsafe {
        libc::signal(
            libc::SIGWINCH,
            on_resize as extern "C" fn(libc::c_int) as libc::sighandler_t,
        );
    }
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic, which is signal-safe.
        unsafe {
            libc::signal(sig, handler);
        }
    }
}

pub fn is_tty(fd: libc::c_int) -> bool {
    // SAFETY: isatty only inspects the descriptor.
    unsafe { libc::isatty(fd) == 1 }
}

/// Puts the terminal in cbreak mode (keys arrive at once, unechoed, and
/// Ctrl-C still sends a signal) until dropped.
pub struct Cbreak {
    fd: libc::c_int,
    saved: libc::termios,
}

impl Cbreak {
    pub fn new(fd: libc::c_int) -> io::Result<Cbreak> {
        // SAFETY: termios is plain data; tcgetattr fills it in or fails.
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut saved) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut t = saved;
        t.c_lflag &= !(libc::ECHO | libc::ICANON);
        t.c_cc[libc::VMIN] = 1;
        t.c_cc[libc::VTIME] = 0;
        if unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &t) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Cbreak { fd, saved })
    }
}

impl Drop for Cbreak {
    fn drop(&mut self) {
        // SAFETY: restores the settings we read in new().
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSADRAIN, &self.saved);
        }
    }
}

/// The terminal's size as (columns, rows).
pub fn size() -> (usize, usize) {
    // SAFETY: winsize is plain data; ioctl fills it in or fails.
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    for fd in [libc::STDOUT_FILENO, libc::STDIN_FILENO, libc::STDERR_FILENO] {
        if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0
            && ws.ws_col > 0
            && ws.ws_row > 0
        {
            return (ws.ws_col as usize, ws.ws_row as usize);
        }
    }
    (80, 24)
}

/// Wait up to timeout seconds for something to read on fd. True if there is.
pub fn wait_readable(fd: libc::c_int, timeout: f64) -> bool {
    let mut p = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = (timeout.max(0.0) * 1000.0).ceil().min(i32::MAX as f64) as libc::c_int;
    // SAFETY: one valid pollfd.
    let n = unsafe { libc::poll(&mut p, 1, ms) };
    n > 0 && p.revents & libc::POLLIN != 0
}

/// Read whatever is waiting on fd (up to 1024 bytes). None once the terminal
/// has gone away.
pub fn read_some(fd: libc::c_int) -> Option<Vec<u8>> {
    let mut buf = [0u8; 1024];
    // SAFETY: reads into a buffer of the given length.
    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    match n {
        n if n > 0 => Some(buf[..n as usize].to_vec()),
        0 => None,
        _ if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => Some(Vec::new()),
        _ => None,
    }
}
