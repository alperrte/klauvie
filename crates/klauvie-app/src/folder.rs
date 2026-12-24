//! Opening a session's workspace folder. The path comes from a hook and is untrusted: it is
//! validated here, and only a local directory reaches the platform opener. The UI never sends
//! a path and never receives the canonical one.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

use serde::Serialize;

/// Why a workspace folder was not opened. Carries no path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderProblem {
    /// The session reported no workspace.
    NoWorkspace,
    /// Empty, relative, a device path or otherwise not a plain local path.
    Invalid,
    /// A UNC path or a network drive. Not opened for security reasons.
    NetworkLocation,
    /// The path does not exist or is not a directory.
    NotFound,
    /// The platform opener could not start.
    OpenFailed,
    /// This platform has no folder opener.
    Unsupported,
}

/// A local directory that passed validation. Only `local_directory` creates one.
#[derive(Clone, PartialEq, Eq)]
pub struct LocalDirectory(PathBuf);

impl LocalDirectory {
    /// The canonical path. Never shown in the UI or written to logs.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl fmt::Debug for LocalDirectory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalDirectory(..)")
    }
}

/// Starts the platform's file manager on a validated directory.
pub trait FolderOpener: Send + Sync + 'static {
    fn open(&self, directory: &LocalDirectory) -> Result<(), FolderProblem>;
}

/// Validates an untrusted workspace path: an absolute local path whose canonical target is
/// an existing directory on a local drive. Symlinks and junctions are followed and their
/// target must pass the same rules.
pub fn local_directory(raw: &str) -> Result<LocalDirectory, FolderProblem> {
    let canonical = local_path(raw)?;
    if !fs::metadata(&canonical)
        .map_err(|_| FolderProblem::NotFound)?
        .is_dir()
    {
        return Err(FolderProblem::NotFound);
    }
    Ok(LocalDirectory(canonical))
}

/// The same rules for an existing file with this extension.
pub(crate) fn local_file(raw: &str, extension: &str) -> Result<(), FolderProblem> {
    let canonical = local_path(raw)?;
    let named = |path: &Path| {
        path.extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
    };
    if !named(Path::new(raw)) || !named(&canonical) {
        return Err(FolderProblem::Invalid);
    }
    if !canonical.is_file() {
        return Err(FolderProblem::NotFound);
    }
    Ok(())
}

fn local_path(raw: &str) -> Result<PathBuf, FolderProblem> {
    check_text(raw)?;
    check_canonical(fs::canonicalize(raw).map_err(|_| FolderProblem::NotFound)?)
}

/// Rules that need no file system access. UNC paths are refused before anything touches them.
fn check_text(raw: &str) -> Result<(), FolderProblem> {
    if raw.trim().is_empty() || raw.len() > 32_767 || raw.chars().any(char::is_control) {
        return Err(FolderProblem::Invalid);
    }
    let unified = raw.replace('/', "\\");
    if unified.starts_with("\\\\?\\") || unified.starts_with("\\\\.\\") {
        return Err(FolderProblem::Invalid);
    }
    if unified.starts_with("\\\\") {
        return Err(FolderProblem::NetworkLocation);
    }
    if cfg!(windows) && !is_drive_absolute(&unified) {
        return Err(FolderProblem::Invalid);
    }
    if !cfg!(windows) && !Path::new(raw).is_absolute() {
        return Err(FolderProblem::Invalid);
    }
    if unified.split('\\').any(is_reserved_name) {
        return Err(FolderProblem::Invalid);
    }
    Ok(())
}

/// `C:\…`: a drive letter, a colon and a separator.
fn is_drive_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

/// Windows device names, with or without an extension: `CON`, `nul.txt`, `COM1` …
fn is_reserved_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.len() == 4
        && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// On Windows `canonicalize` returns `\\?\C:\…` for local drives and `\\?\UNC\…` for network
/// shares, mapped drives included. Only the first is accepted; the prefix is removed so the
/// file manager receives an ordinary path.
#[cfg(windows)]
fn check_canonical(canonical: PathBuf) -> Result<PathBuf, FolderProblem> {
    let text = canonical.to_str().ok_or(FolderProblem::Invalid)?;
    if text.starts_with("\\\\?\\UNC\\") {
        return Err(FolderProblem::NetworkLocation);
    }
    let plain = text.strip_prefix("\\\\?\\").unwrap_or(text);
    if !is_drive_absolute(plain) {
        return Err(FolderProblem::NetworkLocation);
    }
    if plain.split('\\').any(is_reserved_name) {
        return Err(FolderProblem::Invalid);
    }
    Ok(PathBuf::from(plain))
}

#[cfg(not(windows))]
fn check_canonical(canonical: PathBuf) -> Result<PathBuf, FolderProblem> {
    Ok(canonical)
}

/// Where Windows keeps its own programs. They are started from here, never searched in `PATH`.
#[cfg(windows)]
pub(crate) fn windows_directory() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// Opens folders with `explorer.exe` from the Windows directory. No shell, no `cmd /c`: the
/// canonical path is the only argument.
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct WindowsExplorer;

#[cfg(windows)]
impl FolderOpener for WindowsExplorer {
    fn open(&self, directory: &LocalDirectory) -> Result<(), FolderProblem> {
        use std::os::windows::process::CommandExt;
        let path = directory.path().to_str().ok_or(FolderProblem::Invalid)?;
        // Explorer splits its command line at commas, so the path is quoted. A Windows path
        // cannot contain a quote character.
        if path.contains('"') {
            return Err(FolderProblem::Invalid);
        }
        std::process::Command::new(windows_directory().join("explorer.exe"))
            .raw_arg(format!("\"{path}\""))
            .spawn()
            .map(drop)
            .map_err(|_| FolderProblem::OpenFailed)
    }
}

/// Used where no platform opener exists.
#[derive(Debug, Default)]
pub struct NoFolderOpener;

impl FolderOpener for NoFolderOpener {
    fn open(&self, _directory: &LocalDirectory) -> Result<(), FolderProblem> {
        Err(FolderProblem::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_relative_and_device_paths_are_invalid() {
        for raw in [
            "",
            "   ",
            "relative\\dir",
            ".\\here",
            "\\rooted-without-drive",
            "C:relative",
            "\\\\.\\PhysicalDrive0",
            "\\\\?\\C:\\Windows",
            "//./COM1",
            "C:\\work\\CON",
            "C:\\work\\nul.txt",
            "C:\\work\\lpt3\\x",
            "C:\\work\\a\u{0}b",
            "C:\\work\\a\nb",
        ] {
            assert_eq!(local_directory(raw), Err(FolderProblem::Invalid), "{raw:?}");
        }
    }

    #[test]
    fn unc_paths_are_refused_before_any_access() {
        for raw in [
            "\\\\server\\share",
            "//server/share/repo",
            "\\\\127.0.0.1\\c$",
        ] {
            assert_eq!(
                check_text(raw),
                Err(FolderProblem::NetworkLocation),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn reserved_names_match_only_whole_device_names() {
        for name in ["CON", "con", "Nul.txt", "COM1", "lpt9", "AUX ", "CONIN$"] {
            assert!(is_reserved_name(name), "{name}");
        }
        for name in [
            "CONSOLE",
            "COM0",
            "COM10",
            "LPT",
            "console.txt",
            "nullable",
            "aux-tools",
        ] {
            assert!(!is_reserved_name(name), "{name}");
        }
    }

    #[test]
    fn missing_paths_and_files_are_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert_eq!(
            local_directory(missing.to_str().unwrap()),
            Err(FolderProblem::NotFound)
        );
        let file = dir.path().join("file.txt");
        fs::write(&file, b"x").unwrap();
        assert_eq!(
            local_directory(file.to_str().unwrap()),
            Err(FolderProblem::NotFound)
        );
    }

    #[test]
    fn a_local_directory_is_accepted_as_a_plain_canonical_path() {
        let dir = tempfile::tempdir().unwrap();
        let folder = local_directory(dir.path().to_str().unwrap()).unwrap();
        assert!(folder.path().is_dir());
        assert!(!folder.path().to_str().unwrap().starts_with("\\\\"));
        assert_eq!(format!("{folder:?}"), "LocalDirectory(..)");
    }

    #[test]
    fn a_file_counts_only_with_its_extension_and_only_when_it_exists() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
        fs::write(path("a.code-workspace"), b"{}").unwrap();
        fs::write(path("a.exe"), b"").unwrap();
        fs::create_dir(path("b.code-workspace")).unwrap();
        let check = |raw: &str| local_file(raw, "code-workspace");
        assert_eq!(check(&path("a.code-workspace")), Ok(()));
        assert_eq!(check(&path("a.exe")), Err(FolderProblem::Invalid));
        assert_eq!(
            check(&path("b.code-workspace")),
            Err(FolderProblem::NotFound)
        );
        assert_eq!(
            check(&path("c.code-workspace")),
            Err(FolderProblem::NotFound)
        );
        assert_eq!(
            check("--new-window.code-workspace"),
            Err(FolderProblem::Invalid)
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_link_is_opened_only_when_its_target_is_a_local_directory() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        // Creating a symlink needs Developer Mode or elevation; skip where it is not allowed.
        if std::os::windows::fs::symlink_dir(&target, &link).is_err() {
            return;
        }
        let folder = local_directory(link.to_str().unwrap()).unwrap();
        assert_eq!(
            folder.path(),
            local_directory(target.to_str().unwrap()).unwrap().path()
        );
        fs::remove_dir(&target).unwrap();
        assert_eq!(
            local_directory(link.to_str().unwrap()),
            Err(FolderProblem::NotFound)
        );
    }
}
