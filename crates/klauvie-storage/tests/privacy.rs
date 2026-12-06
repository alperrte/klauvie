use std::fs;

use klauvie_storage::{RetentionDays, Storage, StorageError};

#[test]
fn protects_database_and_live_wal_artifacts() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("Unicode – güvenli");
    let mut storage = Storage::open(&directory).unwrap();
    storage
        .transaction(|tx| tx.set_retention_days(RetentionDays::Thirty))
        .unwrap();
    let files = [
        directory.join("klauvie.db"),
        directory.join("klauvie.db-wal"),
        directory.join("klauvie.db-shm"),
    ];

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        for file in &files {
            assert_eq!(
                fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
    #[cfg(windows)]
    {
        use windows_permissions::{
            constants::{SeObjectType, SecurityInformation},
            utilities::current_process_sid,
            wrappers::GetNamedSecurityInfo,
        };
        let sid = current_process_sid().unwrap();
        for file in std::iter::once(&directory).chain(&files) {
            let security = GetNamedSecurityInfo(
                file.as_os_str(),
                SeObjectType::SE_FILE_OBJECT,
                SecurityInformation::Owner | SecurityInformation::Dacl,
            )
            .unwrap();
            assert_eq!(security.owner(), Some(&*sid));
            let dacl = security.dacl().unwrap();
            assert_eq!(dacl.get_ace(0).unwrap().sid(), Some(&*sid));
            assert!(dacl.get_ace(1).is_none());
        }
    }
}

#[test]
fn rejects_an_existing_directory_with_broad_permissions() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("broad");
    fs::create_dir(&directory).unwrap();
    broaden_access(&directory);
    assert!(matches!(
        Storage::open(&directory),
        Err(StorageError::InsecurePath)
    ));
    assert!(!directory.join("klauvie.db").exists());
}

#[test]
fn rejects_a_wal_with_broad_permissions_before_sqlite_touches_it() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("private");
    drop(Storage::open(&directory).unwrap());
    let wal = directory.join("klauvie.db-wal");
    fs::write(&wal, b"fixture-wal").unwrap();
    broaden_access(&wal);
    assert!(matches!(
        Storage::open(&directory),
        Err(StorageError::InsecurePath)
    ));
    assert_eq!(fs::read(wal).unwrap(), b"fixture-wal");
}

fn broaden_access(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if path.is_dir() { 0o755 } else { 0o644 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(windows)]
    {
        use windows_permissions::{
            LocalBox, SecurityDescriptor,
            constants::{SeObjectType, SecurityInformation},
            utilities::current_process_sid,
            wrappers::SetNamedSecurityInfo,
        };
        let sid = current_process_sid().unwrap();
        let flags = if path.is_dir() { "OICI" } else { "" };
        let broad: LocalBox<SecurityDescriptor> =
            format!("D:P(A;{flags};FA;;;{sid})(A;{flags};FR;;;WD)")
                .parse()
                .unwrap();
        SetNamedSecurityInfo(
            path.as_os_str(),
            SeObjectType::SE_FILE_OBJECT,
            SecurityInformation::Dacl | SecurityInformation::ProtectedDacl,
            None,
            None,
            broad.dacl(),
            None,
        )
        .unwrap();
    }
}

#[cfg(unix)]
#[test]
fn rejects_an_existing_symlinked_wal_before_open() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("private");
    drop(Storage::open(&directory).unwrap());
    let sentinel = root.path().join("sentinel");
    fs::write(&sentinel, b"sentinel").unwrap();
    symlink(&sentinel, directory.join("klauvie.db-wal")).unwrap();
    assert!(matches!(
        Storage::open(&directory),
        Err(StorageError::InsecurePath)
    ));
    assert_eq!(fs::read(sentinel).unwrap(), b"sentinel");
}
