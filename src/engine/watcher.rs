use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const WATCHED_EVENTS: u32 =
    libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_MOVED_FROM | libc::IN_DELETE | libc::IN_CREATE;

/// Becomes readable when a file in one of the watched directories changes.
/// Watching directories rather than files sees the atomic renames that
/// replace a file.
pub struct Watcher {
    fd: OwnedFd,
}

impl Watcher {
    pub fn new(directories: &[&Path]) -> io::Result<Self> {
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        for directory in directories {
            let directory = CString::new(directory.as_os_str().as_bytes()).map_err(io::Error::other)?;
            if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), directory.as_ptr(), WATCHED_EVENTS) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Self { fd })
    }

    pub fn drain(&self) {
        let mut buffer = [0u8; 4096];
        while unsafe { libc::read(self.fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) } > 0 {}
    }
}

impl AsRawFd for Watcher {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}
