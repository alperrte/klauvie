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
            constants::{AceFlags, SeObjectType, SecurityInformation},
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
            let entry = dacl.get_ace(0).unwrap();
            assert_eq!(entry.sid(), Some(&*sid));
            if file == &directory {
                assert!(
                    entry
                        .flags()
                        .contains(AceFlags::ObjectInherit | AceFlags::ContainerInherit)
                );
            } else {
                assert!(entry.flags().contains(AceFlags::Inherited));
            }
            assert!(dacl.get_ace(1).is_none());
        }
    }
}

#[test]
fn opening_missing_primary_preserves_wal_and_recovery_files() {
    let root = tempfile::tempdir().unwrap();
    for name in [
        "daily-1042.db",
        "pre-migration-AbCd09.db",
        "pre-migration-AbCd09.tmp",
        "klauvie.db-wal",
    ] {
        let path = root.path().join(name.replace('.', "-"));
        drop(Storage::open(&path).unwrap());
        fs::remove_file(path.join("klauvie.db")).unwrap();
        let artifact = path.join(name);
        fs::write(&artifact, b"synthetic unverified artifact").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&artifact, fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert!(matches!(
            Storage::open(&path),
            Err(StorageError::UnprovenRecovery)
        ));
        assert!(!path.join("klauvie.db").exists());
        assert_eq!(
            fs::read(artifact).unwrap(),
            b"synthetic unverified artifact"
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_rejects_junction_and_accepts_private_unicode_long_path() {
    let root = tempfile::tempdir().unwrap();
    let real = root.path().join("real");
    drop(Storage::open(&real).unwrap());
    let junction = root.path().join("junction");
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:KLAUVIE_TEST_JUNCTION -Target $env:KLAUVIE_TEST_DEST | Out-Null"])
        .env("KLAUVIE_TEST_JUNCTION", &junction)
        .env("KLAUVIE_TEST_DEST", &real)
        .status().unwrap();
    assert!(status.success());
    assert!(matches!(
        Storage::open(&junction),
        Err(StorageError::InsecurePath)
    ));
    fs::remove_dir(&junction).unwrap();
    assert!(real.join("klauvie.db").is_file());

    let mut deep = root.path().to_owned();
    for _ in 0..6 {
        deep.push("Türkçe-çalışma-klasörü-korunan-veri-dizini-0123456789");
        fs::create_dir(&deep).unwrap();
    }
    let directory = deep.join("kalıcı-veri");
    assert!(directory.as_os_str().len() > 260);
    let mut storage = Storage::open(&directory).unwrap();
    storage
        .transaction(|tx| tx.set_retention_days(RetentionDays::Thirty))
        .unwrap();
    drop(storage);
    assert_eq!(
        Storage::open(&directory).unwrap().retention_days().unwrap(),
        RetentionDays::Thirty
    );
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
