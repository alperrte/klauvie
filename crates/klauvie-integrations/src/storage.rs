use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use crate::HookError;

const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;

fn link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

pub(crate) fn check_directory(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !link(&meta) {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

pub(crate) fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, HookError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !meta.is_file() || link(&meta) {
        return Err(HookError::UnsafePath);
    }
    let mut contents = Vec::new();
    File::open(path)?
        .take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut contents)?;
    if contents.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(HookError::InvalidSettings);
    }
    Ok(Some(contents))
}

struct Lease {
    file: Option<File>,
    path: PathBuf,
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn replace(
    path: &Path,
    expected: Option<&[u8]>,
    bytes: &[u8],
    recheck: impl Fn() -> Result<(), HookError>,
) -> Result<Option<PathBuf>, HookError> {
    let parent = path.parent().ok_or(HookError::UnsafePath)?;
    check_directory(parent)?;
    if parent.canonicalize()? != parent {
        return Err(HookError::UnsafePath);
    }
    let lock_path = parent.join(".klauvie-hooks.lock");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                HookError::ConcurrentChange
            } else {
                error.into()
            }
        })?;
    let _lease = Lease {
        file: Some(file),
        path: lock_path,
    };
    let validate = || {
        check_directory(parent)?;
        if parent.canonicalize()? != parent || read_optional(path)?.as_deref() != expected {
            return Err(HookError::ConcurrentChange);
        }
        recheck()
    };
    validate()?;

    let original = if expected.is_some() {
        Some(open_original(path)?)
    } else {
        None
    };
    let mut replacement = tempfile::Builder::new()
        .prefix(".klauvie-change-")
        .tempfile_in(parent)?;
    if let Some(original) = &original {
        preserve_permissions(original, replacement.as_file())?;
    }
    replacement.write_all(bytes)?;
    replacement.as_file().sync_all()?;

    let mut backup = None;
    if let Some((expected, original)) = expected.zip(original.as_ref()) {
        let mut temporary = tempfile::Builder::new()
            .prefix(".klauvie-backup-")
            .tempfile_in(parent)?;
        preserve_permissions(original, temporary.as_file())?;
        temporary.write_all(expected)?;
        temporary.as_file().sync_all()?;
        backup = Some(temporary.into_temp_path());
    }
    validate()?;
    if let Some(file) = &original {
        preserve_permissions(file, replacement.as_file())?;
        if let Some(existing) = &backup {
            preserve_permissions(file, &File::open(existing)?)?;
        }
    }
    let saved = backup
        .map(|file| file.keep().map_err(|error| HookError::Io(error.error)))
        .transpose()?;
    validate()?;
    // Windows's rename implementation requires the original destination handle closed.
    drop(original);
    if expected.is_some() {
        replacement
            .persist(path)
            .map_err(|error| HookError::Io(error.error))?;
    } else {
        replacement
            .persist_noclobber(path)
            .map_err(|error| HookError::Io(error.error))?;
    }
    Ok(saved)
}

fn open_original(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_DELETE. Reject a concurrent write handle.
        options.share_mode(0x5);
    }
    options.open(path)
}

fn preserve_permissions(original: &File, staged: &File) -> Result<(), HookError> {
    #[cfg(windows)]
    {
        use windows_permissions::{
            constants::{SeObjectType, SecurityInformation},
            wrappers::{ConvertSecurityDescriptorToStringSecurityDescriptor, GetSecurityInfo},
        };
        let info =
            SecurityInformation::Owner | SecurityInformation::Group | SecurityInformation::Dacl;
        let descriptor = |file: &File| -> io::Result<_> {
            let sd = GetSecurityInfo(file, SeObjectType::SE_FILE_OBJECT, info)?;
            ConvertSecurityDescriptorToStringSecurityDescriptor(&sd, info)
        };
        if descriptor(original)? != descriptor(staged)? {
            return Err(HookError::UnsafePermissions);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let source = original.metadata()?;
        let target = staged.metadata()?;
        if source.uid() != target.uid() || source.gid() != target.gid() {
            return Err(HookError::UnsafePermissions);
        }
        staged.set_permissions(source.permissions())?;
    }
    #[cfg(not(any(windows, unix)))]
    return Err(HookError::UnsafePermissions);
    Ok(())
}
