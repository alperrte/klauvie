use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{self, Path, PathBuf},
};

use serde::Serialize;

use crate::Provider;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Default)]
pub struct DiscoveryInput {
    pub home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
    pub explicit_dirs: Vec<(Provider, PathBuf)>,
    pub projects: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Serialize)]
pub struct ConfigurationId {
    pub provider: Provider,
    pub directory: PathBuf,
}

impl ConfigurationId {
    pub fn resolve_explicit(provider: Provider, directory: &Path) -> Result<Self, DirectoryStatus> {
        let (directory, status) = resolve_directory(directory, DiscoveryMethod::ExplicitDirectory);
        match status {
            DirectoryStatus::Checked => Ok(Self {
                provider,
                directory,
            }),
            other => Err(other),
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    User,
    Project,
    ProjectLocal,
    Profile,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMethod {
    DefaultLocation,
    Environment,
    ExplicitDirectory,
    ProjectDirectory,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryStatus {
    Checked,
    Missing,
    NotDirectory,
    Unreadable,
    SkippedLink,
    NoConfigurationFiles,
    FileCheckFailed,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    ValidSyntax,
    InvalidSyntax,
    Unreadable,
    TooLarge,
    NotRegularFile,
    SkippedLink,
}

#[derive(Debug, Serialize)]
pub struct ConfigurationFile {
    pub name: String,
    pub scopes: BTreeSet<Scope>,
    pub status: FileStatus,
}

#[derive(Debug, Serialize)]
pub struct AgentConfiguration {
    pub id: ConfigurationId,
    pub scopes: BTreeSet<Scope>,
    pub discovery_methods: BTreeSet<DiscoveryMethod>,
    pub status: DirectoryStatus,
    pub files: Vec<ConfigurationFile>,
}

pub fn discover(input: &DiscoveryInput) -> Vec<AgentConfiguration> {
    let mut configurations = BTreeMap::new();
    for (provider, folder, override_dir) in [
        (Provider::Claude, ".claude", &input.claude_config_dir),
        (Provider::Codex, ".codex", &input.codex_home),
    ] {
        if let Some(home) = &input.home {
            register(
                &mut configurations,
                provider,
                &home.join(folder),
                DiscoveryMethod::DefaultLocation,
            );
        }
        if let Some(directory) = override_dir
            .as_ref()
            .filter(|dir| !dir.as_os_str().is_empty())
        {
            register(
                &mut configurations,
                provider,
                directory,
                DiscoveryMethod::Environment,
            );
        }
        for project in &input.projects {
            register(
                &mut configurations,
                provider,
                &project.join(folder),
                DiscoveryMethod::ProjectDirectory,
            );
        }
    }
    for (provider, directory) in &input.explicit_dirs {
        register(
            &mut configurations,
            *provider,
            directory,
            DiscoveryMethod::ExplicitDirectory,
        );
    }

    configurations.into_values().map(inspect).collect()
}

fn register(
    configurations: &mut BTreeMap<ConfigurationId, AgentConfiguration>,
    provider: Provider,
    directory: &Path,
    method: DiscoveryMethod,
) {
    let (directory, status) = resolve_directory(directory, method);
    let id = ConfigurationId {
        provider,
        directory,
    };
    let configuration = configurations
        .entry(id.clone())
        .or_insert_with(|| AgentConfiguration {
            id,
            scopes: BTreeSet::new(),
            discovery_methods: BTreeSet::new(),
            status,
            files: Vec::new(),
        });
    let scope = match method {
        DiscoveryMethod::ProjectDirectory => Scope::Project,
        _ => Scope::User,
    };
    configuration.scopes.insert(scope);
    configuration.discovery_methods.insert(method);
}

fn resolve_directory(directory: &Path, method: DiscoveryMethod) -> (PathBuf, DirectoryStatus) {
    let Ok(absolute) = path::absolute(directory) else {
        return (directory.to_path_buf(), DirectoryStatus::Unreadable);
    };
    let metadata = match fs::symlink_metadata(&absolute) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return (absolute, DirectoryStatus::Missing);
        }
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            return (absolute, DirectoryStatus::NotDirectory);
        }
        Err(_) => return (absolute, DirectoryStatus::Unreadable),
    };
    if method == DiscoveryMethod::ProjectDirectory && is_link(&metadata) {
        return (absolute, DirectoryStatus::SkippedLink);
    }
    match fs::canonicalize(&absolute) {
        Ok(canonical) => {
            let status = match fs::metadata(&canonical) {
                Ok(metadata) if metadata.is_dir() => DirectoryStatus::Checked,
                Ok(_) => DirectoryStatus::NotDirectory,
                Err(_) => DirectoryStatus::Unreadable,
            };
            (canonical, status)
        }
        Err(_) => (absolute, DirectoryStatus::Unreadable),
    }
}

fn inspect(mut configuration: AgentConfiguration) -> AgentConfiguration {
    if configuration.status != DirectoryStatus::Checked {
        return configuration;
    }
    let has_user = configuration.scopes.contains(&Scope::User);
    let has_project = configuration.scopes.contains(&Scope::Project);
    let mut candidates = BTreeMap::<String, BTreeSet<Scope>>::new();
    let mut listing_failed = false;
    match configuration.id.provider {
        Provider::Claude => {
            if has_user {
                candidates
                    .entry("settings.json".into())
                    .or_default()
                    .insert(Scope::User);
            }
            if has_project {
                candidates
                    .entry("settings.json".into())
                    .or_default()
                    .insert(Scope::Project);
                candidates
                    .entry("settings.local.json".into())
                    .or_default()
                    .insert(Scope::ProjectLocal);
            }
        }
        Provider::Codex => {
            for name in ["config.toml", "hooks.json"] {
                candidates.insert(name.into(), configuration.scopes.clone());
            }
            if has_user {
                // Codex profiles are sibling files of config.toml.
                match fs::read_dir(&configuration.id.directory) {
                    Ok(entries) => {
                        for entry in entries {
                            let Ok(entry) = entry else {
                                listing_failed = true;
                                continue;
                            };
                            if let Ok(name) = entry.file_name().into_string()
                                && let Some(profile) = name.strip_suffix(".config.toml")
                                && valid_profile_name(profile)
                            {
                                candidates.insert(name, BTreeSet::from([Scope::Profile]));
                            }
                        }
                    }
                    Err(_) => listing_failed = true,
                }
            }
        }
    }
    for (name, scopes) in candidates {
        if let Some(status) = check_file(&configuration.id.directory.join(&name)) {
            configuration.files.push(ConfigurationFile {
                name,
                scopes,
                status,
            });
        }
    }
    configuration.status = if listing_failed {
        DirectoryStatus::Unreadable
    } else if configuration.files.is_empty() {
        DirectoryStatus::NoConfigurationFiles
    } else if configuration
        .files
        .iter()
        .any(|file| file.status != FileStatus::ValidSyntax)
    {
        DirectoryStatus::FileCheckFailed
    } else {
        DirectoryStatus::Checked
    };
    configuration
}

pub fn valid_profile_name(profile: &str) -> bool {
    !profile.is_empty()
        && profile
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
}

fn check_file(path: &Path) -> Option<FileStatus> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return Some(FileStatus::Unreadable),
    };
    if is_link(&metadata) {
        return Some(FileStatus::SkippedLink);
    }
    if !metadata.is_file() {
        return Some(FileStatus::NotRegularFile);
    }
    if metadata.len() > MAX_CONFIG_BYTES {
        return Some(FileStatus::TooLarge);
    }

    let Ok(file) = open_config(path) else {
        return Some(FileStatus::Unreadable);
    };
    let Ok(opened_metadata) = file.metadata() else {
        return Some(FileStatus::Unreadable);
    };
    if is_link(&opened_metadata) {
        return Some(FileStatus::SkippedLink);
    }
    if !opened_metadata.is_file() {
        return Some(FileStatus::NotRegularFile);
    }
    let mut bytes = Vec::new();
    if file
        .take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Some(FileStatus::Unreadable);
    }
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Some(FileStatus::TooLarge);
    }
    let valid = match path.extension().and_then(|extension| extension.to_str()) {
        Some("toml") => {
            std::str::from_utf8(&bytes).is_ok_and(|text| text.parse::<toml::Table>().is_ok())
        }
        _ => serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&bytes).is_ok(),
    };
    Some(if valid {
        FileStatus::ValidSyntax
    } else {
        FileStatus::InvalidSyntax
    })
}

#[cfg(windows)]
fn open_config(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

#[cfg(not(windows))]
fn open_config(path: &Path) -> io::Result<File> {
    File::open(path)
}

#[cfg(windows)]
fn is_link(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(metadata: &Metadata) -> bool {
    metadata.is_symlink()
}
