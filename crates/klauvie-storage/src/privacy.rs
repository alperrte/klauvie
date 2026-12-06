use std::{
    fs::{self, Metadata, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
};

use crate::{Result, StorageError};

pub(crate) fn directory(path: &Path) -> Result<PathBuf> {
    let path = canonical_leaf(path)?;
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    match builder.create(&path) {
        Ok(()) => {
            #[cfg(windows)]
            windows::seal_directory(&path)?;
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    verify(&path, true)?;
    Ok(path)
}

pub(crate) fn existing_directory(path: &Path) -> Result<PathBuf> {
    let path = canonical_leaf(path)?;
    verify(&path, true)?;
    Ok(path)
}

fn canonical_leaf(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(StorageError::InsecurePath);
    }
    let parent = path.parent().ok_or(StorageError::InsecurePath)?;
    let leaf = path.file_name().ok_or(StorageError::InsecurePath)?;
    let parent = parent.canonicalize()?;
    #[cfg(windows)]
    if !matches!(parent.components().next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err(StorageError::InsecurePath);
    }
    Ok(parent.join(leaf))
}

pub(crate) fn prepare_database(path: &Path) -> Result<()> {
    check_files(path)?;
    prepare_file(path)
}

pub(crate) fn prepare_file(path: &Path) -> Result<()> {
    if !path.exists() {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    verify(path, false)
}

pub(crate) fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

pub(crate) fn check_files(path: &Path) -> Result<()> {
    for file in [
        path.to_path_buf(),
        sidecar(path, "-wal"),
        sidecar(path, "-shm"),
        sidecar(path, "-journal"),
    ] {
        match fs::symlink_metadata(&file) {
            Ok(meta) => verify_metadata(&file, &meta, false)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub(crate) fn verify(path: &Path, directory: bool) -> Result<()> {
    verify_metadata(path, &fs::symlink_metadata(path)?, directory)
}

fn verify_metadata(path: &Path, metadata: &Metadata, directory: bool) -> Result<()> {
    if metadata.file_type().is_symlink()
        || (directory && !metadata.is_dir())
        || (!directory && !metadata.is_file())
    {
        return Err(StorageError::InsecurePath);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & windows::REPARSE_POINT != 0 {
            return Err(StorageError::InsecurePath);
        }
        windows::verify_acl(path, directory)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        let expected_mode = if directory { 0o700 } else { 0o600 };
        if metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o777 != expected_mode
            || (!directory && metadata.nlink() != 1)
        {
            return Err(StorageError::InsecurePath);
        }
    }
    #[cfg(not(any(windows, unix)))]
    return Err(StorageError::InsecurePath);
    Ok(())
}

#[cfg(windows)]
mod windows {
    use std::{
        fs::{File, OpenOptions},
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::Path,
    };

    use windows_permissions::{
        LocalBox, SecurityDescriptor,
        constants::{AceType, SeObjectType, SecurityInformation},
        utilities::current_process_sid,
        wrappers::{
            ConvertSecurityDescriptorToStringSecurityDescriptor, GetSecurityInfo, SetSecurityInfo,
        },
    };

    use crate::{Result, StorageError};

    const FILE: SeObjectType = SeObjectType::SE_FILE_OBJECT;
    pub(super) const REPARSE_POINT: u32 = 0x400;
    const READ_CONTROL: u32 = 0x0002_0000;
    const WRITE_DAC: u32 = 0x0004_0000;
    const READ_ATTRIBUTES: u32 = 0x80;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;

    fn security_handle(path: &Path, directory: bool, access: u32) -> Result<File> {
        let file = OpenOptions::new()
            .access_mode(access | READ_ATTRIBUTES)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(path)
            .map_err(|_| StorageError::InsecurePath)?;
        let metadata = file.metadata().map_err(|_| StorageError::InsecurePath)?;
        if metadata.file_attributes() & REPARSE_POINT != 0
            || (directory && !metadata.is_dir())
            || (!directory && !metadata.is_file())
        {
            return Err(StorageError::InsecurePath);
        }
        Ok(file)
    }

    pub(super) fn seal_directory(path: &Path) -> Result<()> {
        let sid = current_process_sid().map_err(|_| StorageError::InsecurePath)?;
        let mut handle = security_handle(path, true, READ_CONTROL | WRITE_DAC)?;
        let original = GetSecurityInfo(&handle, FILE, SecurityInformation::Owner)
            .map_err(|_| StorageError::InsecurePath)?;
        if original.owner() != Some(&sid) {
            return Err(StorageError::InsecurePath);
        }
        let private: LocalBox<SecurityDescriptor> = format!("D:P(A;OICI;FA;;;{sid})")
            .parse()
            .map_err(|_| StorageError::InsecurePath)?;
        SetSecurityInfo(
            &mut handle,
            FILE,
            SecurityInformation::Dacl | SecurityInformation::ProtectedDacl,
            None,
            None,
            private.dacl(),
            None,
        )
        .map_err(|_| StorageError::InsecurePath)
    }

    pub(super) fn verify_acl(path: &Path, directory: bool) -> Result<()> {
        let sid = current_process_sid().map_err(|_| StorageError::InsecurePath)?;
        let handle = security_handle(path, directory, READ_CONTROL)?;
        let descriptor = GetSecurityInfo(
            &handle,
            FILE,
            SecurityInformation::Owner | SecurityInformation::Dacl,
        )
        .map_err(|_| StorageError::InsecurePath)?;
        let acl = descriptor.dacl().ok_or(StorageError::InsecurePath)?;
        let ace = acl.get_ace(0).ok_or(StorageError::InsecurePath)?;
        if descriptor.owner() != Some(&sid)
            || acl.get_ace(1).is_some()
            || ace.ace_type() != AceType::ACCESS_ALLOWED_ACE_TYPE
            || ace.sid() != Some(&sid)
        {
            return Err(StorageError::InsecurePath);
        }
        if directory {
            let dacl = ConvertSecurityDescriptorToStringSecurityDescriptor(
                &descriptor,
                SecurityInformation::Dacl,
            )
            .map_err(|_| StorageError::InsecurePath)?;
            let dacl = dacl.to_str().ok_or(StorageError::InsecurePath)?;
            let (flags, entry) = dacl.split_once('(').ok_or(StorageError::InsecurePath)?;
            if !flags.starts_with("D:P") || !entry.starts_with("A;OICI;FA;;;") {
                return Err(StorageError::InsecurePath);
            }
        }
        Ok(())
    }
}
