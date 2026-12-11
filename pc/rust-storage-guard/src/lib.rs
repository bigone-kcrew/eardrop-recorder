//! Experimental capability-based storage primitives. Not wired to a receiver.
//! SQLite and token paths still require separate protection before network use.
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::{ambient_authority, fs::{Dir, OpenOptions}};
use std::{fs::File, io::{self, Read, Write}, path::{Component, Path}};
#[cfg(windows)]
use std::path::PathBuf;

/// Holds a directory capability and a process-wide advisory lock.
pub struct Guard { directory: Dir, _lock: File }

fn single_component(path: &Path) -> io::Result<()> {
    let mut parts = path.components();
    if matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none() { Ok(()) }
    else { Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid storage name")) }
}

/// Walk each existing component without following links. Relative paths are not accepted.
fn open_root(path: &Path) -> io::Result<Dir> {
    if !path.is_absolute() { return Err(io::Error::new(io::ErrorKind::InvalidInput, "storage path must be absolute")); }
    #[cfg(unix)]
    let mut directory = Dir::open_ambient_dir("/", ambient_authority())?;
    #[cfg(windows)]
    let mut directory = {
        use std::path::Prefix;
        let prefix = match path.components().next() {
            Some(Component::Prefix(prefix)) => prefix,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsupported storage root")),
        };
        if !matches!(prefix.kind(), Prefix::Disk(_)) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "network or device storage root is unsupported"));
        }
        let mut root = PathBuf::from(prefix.as_os_str()); root.push("\\");
        Dir::open_ambient_dir(root, ambient_authority())?
    };
    #[cfg(not(any(unix, windows)))]
    return Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported platform"));

    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => {},
            Component::Normal(name) => directory = directory.open_dir_nofollow(name)?,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid storage path")),
        }
    }
    Ok(directory)
}

impl Guard {
    pub fn acquire(root: &Path) -> io::Result<Self> {
        let directory = open_root(root)?;
        #[cfg(windows)]
        let lock = {
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true).follow(FollowSymlinks::No);
        // On Windows deny delete sharing while locked so the lock name cannot be swapped.
        use cap_std::fs::OpenOptionsExt; opts.share_mode(0x1 | 0x2);
        let lock = directory.open_with(".eardrop-receiver.lock", &opts)?.into_std();
        if !lock.metadata()?.is_file() { return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid lock")); }
        lock
        };
        // Unix directory locks cannot be defeated by unlinking or replacing the lock file.
        #[cfg(unix)]
        let lock = {
            use std::os::fd::{AsRawFd, FromRawFd};
            // cap-std may hold an O_PATH descriptor; open "." relative to it
            // to obtain a lockable descriptor for the exact same directory.
            let fd = unsafe { libc::openat(directory.as_raw_fd(), c".".as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW) };
            if fd < 0 { return Err(io::Error::last_os_error()); }
            unsafe { File::from_raw_fd(fd) }
        };
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            // flock supports an exclusive advisory lock on a read-only directory fd.
            if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        #[cfg(windows)]
        lock.try_lock().map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "storage in use"))?;
        Ok(Self { directory, _lock: lock })
    }

    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let path = Path::new(name); single_component(path)?;
        let mut opts = OpenOptions::new(); opts.read(true).follow(FollowSymlinks::No);
        let mut file = self.directory.open_with(path, &opts)?;
        if !file.metadata()?.is_file() { return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid file")); }
        let mut data = Vec::new(); file.read_to_end(&mut data)?; Ok(data)
    }

    /// Create only; an existing file or link is never replaced.
    pub fn create(&self, name: &str, data: &[u8]) -> io::Result<()> {
        let path = Path::new(name); single_component(path)?;
        let mut opts = OpenOptions::new(); opts.write(true).create_new(true).follow(FollowSymlinks::No);
        let mut file = self.directory.open_with(path, &opts)?;
        file.write_all(data)?; file.sync_all()
    }
}
