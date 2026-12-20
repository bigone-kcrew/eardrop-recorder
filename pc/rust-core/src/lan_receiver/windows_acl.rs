//! Create the dedicated store with a protected directory DACL on its first handle.
//! Only verify existing ACLs. Administrators and the owning account are trusted.
use std::{
    ffi::c_void,
    fs, io, mem,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr,
};
use windows_sys::Win32::{
    Foundation::{LocalFree, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
    Security::{Authorization::*, *},
    Storage::FileSystem::{
        CreateDirectoryW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, READ_CONTROL,
    },
    System::{
        SystemServices::{ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "private recorder store permissions required",
    )
}

struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}

struct Identity(Vec<usize>);
impl Identity {
    fn current() -> io::Result<Self> {
        let mut raw = ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut size = 0;
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &mut size,
            )
        };
        if size == 0
            || io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32)
        {
            return Err(denied());
        }
        let mut buf = vec![0usize; (size as usize).div_ceil(mem::size_of::<usize>())];
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buf.as_mut_ptr().cast(),
                size,
                &mut size,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(buf))
    }
    fn sid(&self) -> PSID {
        unsafe { (*(self.0.as_ptr().cast::<TOKEN_USER>())).User.Sid }
    }
    fn trusted(&self, sid: PSID) -> bool {
        !sid.is_null()
            && unsafe {
                IsValidSid(sid) != 0
                    && (EqualSid(sid, self.sid()) != 0
                        || IsWellKnownSid(sid, WinLocalSystemSid) != 0
                        || IsWellKnownSid(sid, WinBuiltinAdministratorsSid) != 0)
            }
    }
    fn string_sid(&self) -> io::Result<String> {
        let mut raw = ptr::null_mut();
        if unsafe { ConvertSidToStringSidW(self.sid(), &mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _value = Local(raw.cast());
        // ConvertSidToStringSidW returns a NUL-terminated system-generated SID.
        let mut n = 0;
        unsafe {
            while *raw.add(n) != 0 {
                n += 1;
            }
            String::from_utf16(std::slice::from_raw_parts(raw, n)).map_err(|_| denied())
        }
    }
}

pub(super) fn create_private_directory(root: &Path) -> io::Result<()> {
    let user = Identity::current()?;
    // The DACL is present at creation, before writing the private key. Protected
    // DACLs suppress any inheritable grants to broad groups on the parent.
    let sddl = format!(
        "D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
        user.string_sid()?
    );
    let wide: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
    let mut descriptor = ptr::null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _sd = Local(descriptor);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let mut name: Vec<u16> = root.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    check_item(root, &user, true)?;
    Ok(())
}

fn check_item(path: &Path, user: &Identity, root: bool) -> io::Result<bool> {
    let file = fs::OpenOptions::new()
        .access_mode(READ_CONTROL)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(denied());
    }
    let (mut owner, mut acl, mut descriptor) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    let result = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            ptr::null_mut(),
            &mut acl,
            ptr::null_mut(),
            &mut descriptor,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    let _sd = Local(descriptor);
    if !user.trusted(owner) || acl.is_null() || unsafe { IsValidAcl(acl) } == 0 {
        return Err(denied());
    }
    if root {
        let (mut flags, mut revision) = (0, 0);
        if unsafe { GetSecurityDescriptorControl(descriptor, &mut flags, &mut revision) } == 0
            || flags & SE_DACL_PROTECTED == 0
            || !metadata.is_dir()
        {
            return Err(denied());
        }
    }
    let mut inherits_user = false;
    for n in 0..unsafe { (*acl).AceCount } {
        let mut raw = ptr::null_mut();
        if unsafe { GetAce(acl, n.into(), &mut raw) } == 0 {
            return Err(denied());
        }
        let header = unsafe { &*raw.cast::<ACE_HEADER>() };
        match header.AceType as u32 {
            ACCESS_DENIED_ACE_TYPE => continue,
            ACCESS_ALLOWED_ACE_TYPE => {
                let ace = unsafe { &*raw.cast::<ACCESS_ALLOWED_ACE>() };
                let sid = ptr::addr_of!(ace.SidStart).cast_mut().cast::<c_void>();
                if !user.trusted(sid) {
                    return Err(denied());
                }
                let flags = header.AceFlags as u32;
                let inherit = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
                if unsafe { EqualSid(user.sid(), sid) } != 0
                    && flags & inherit == inherit
                    && flags & (NO_PROPAGATE_INHERIT_ACE | INHERIT_ONLY_ACE) == 0
                    && ace.Mask & FILE_ALL_ACCESS == FILE_ALL_ACCESS
                {
                    inherits_user = true;
                }
            }
            _ => return Err(denied()),
        }
    }
    if metadata.is_dir() && !inherits_user {
        return Err(denied());
    }
    Ok(metadata.is_dir())
}

pub(super) fn check_store(root: &Path) -> io::Result<()> {
    let user = Identity::current()?;
    for ancestor in root.ancestors() {
        if fs::symlink_metadata(ancestor)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(denied());
        }
    }
    check_item(root, &user, true)?;
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if check_item(&path, &user, false)? {
                dirs.push(path);
            }
        }
    }
    Ok(())
}
