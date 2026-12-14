use mousecurve_profile::{FileError, Settings};
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const WATCHED_EVENTS: u32 = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_MOVED_FROM | libc::IN_DELETE;

pub struct SettingsWatcher {
    fd: OwnedFd,
    path: PathBuf,
}

impl SettingsWatcher {
    pub fn new(path: &Path) -> io::Result<Self> {
        let directory = path.parent().ok_or_else(|| io::Error::other("the settings file has no directory"))?;
        fs::create_dir_all(directory)?;
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let directory = CString::new(directory.as_os_str().as_bytes()).map_err(io::Error::other)?;
        if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), directory.as_ptr(), WATCHED_EVENTS) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, path: path.to_path_buf() })
    }

    pub fn drain(&self) {
        let mut buffer = [0u8; 4096];
        while unsafe { libc::read(self.fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) } > 0 {}
    }

    pub fn load(&self) -> Result<Settings, FileError> {
        Settings::load(&self.path)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl AsRawFd for SettingsWatcher {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}
