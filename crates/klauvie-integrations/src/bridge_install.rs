//! Adding Klauvie's own extension to VS Code. The package lies next to Klauvie's program, like
//! the hook forwarder, and nothing is downloaded. VS Code's own command line does the work.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{
    environment::{BRIDGE_VERSION, BridgeTarget},
    provider_read::quiet_command,
};

/// The extension this version of Klauvie works with, as a file VS Code can install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgePackage(PathBuf);

impl BridgePackage {
    /// Looks in the folder of Klauvie's program and nowhere else. The version is part of the
    /// name, so a package left over from another version of Klauvie is not used.
    pub fn beside(program_folder: &Path) -> Option<Self> {
        let [major, minor, patch] = BRIDGE_VERSION;
        let file = program_folder.join(format!("klauvie-bridge-{major}.{minor}.{patch}.vsix"));
        // A link could lead to a file somebody else can write.
        let ordinary = file.is_absolute() && fs::symlink_metadata(&file).ok()?.is_file();
        ordinary.then_some(Self(file))
    }

    /// Lets VS Code add the extension and waits for it. An `Ok` only means that VS Code did not
    /// complain: whether the extension is there is for a new look at the computer to say.
    pub fn install(&self, target: &BridgeTarget) -> io::Result<()> {
        // Without `--force` VS Code keeps a newer version that is already there.
        let mut command = quiet_command(&target.command);
        without_editor_variables(&mut command);
        let status = command
            .arg("--install-extension")
            .arg(&self.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        status
            .success()
            .then_some(())
            .ok_or(io::Error::from(io::ErrorKind::Other))
    }
}

/// For starting VS Code or its command line: takes out the variables Klauvie inherits when it was
/// itself started from VS Code; they would turn it into plain Node. Where the user keeps their
/// extensions is a setting of their own and stays.
pub fn without_editor_variables(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy().to_uppercase();
        let inherited = text == "ELECTRON_RUN_AS_NODE" || text.starts_with("VSCODE_");
        if inherited && text != "VSCODE_EXTENSIONS" {
            command.env_remove(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_package_of_this_version_next_to_klauvie_is_used() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Çağrı Işık");
        fs::create_dir(&folder).unwrap();
        assert_eq!(BridgePackage::beside(&folder), None);

        fs::write(folder.join("klauvie-bridge-0.0.9.vsix"), "old").unwrap();
        assert_eq!(BridgePackage::beside(&folder), None);

        let current = folder.join("klauvie-bridge-0.1.0.vsix");
        fs::create_dir(&current).unwrap();
        assert_eq!(BridgePackage::beside(&folder), None);
        fs::remove_dir(&current).unwrap();
        fs::write(&current, "package").unwrap();
        assert_eq!(BridgePackage::beside(&folder), Some(BridgePackage(current)));
    }
}
