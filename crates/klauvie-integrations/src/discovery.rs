use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use klauvie_domain::Provider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    User,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Configuration {
    pub provider: Provider,
    pub directory: PathBuf,
    pub scope: Scope,
}

impl Configuration {
    pub fn wire_id(&self) -> String {
        let mut hash = blake3::Hasher::new_derive_key("Klauvie configuration identity v1");
        hash.update(&[match self.provider {
            Provider::Claude => 0,
            Provider::Codex => 1,
        }]);
        hash.update(&[match self.scope {
            Scope::User => 0,
            Scope::Project => 1,
        }]);
        hash.update(self.directory.as_os_str().as_encoded_bytes());
        hash.finalize().to_hex().to_string()
    }
    pub fn from_directory(provider: Provider, scope: Scope, path: &Path) -> io::Result<Self> {
        super::storage::check_directory(path)?;
        Ok(Self {
            provider,
            scope,
            directory: fs::canonicalize(path)?,
        })
    }

    pub fn hooks_path(&self) -> PathBuf {
        self.directory.join(match (self.provider, self.scope) {
            (Provider::Claude, Scope::User) => "settings.json",
            (Provider::Claude, Scope::Project) => "settings.local.json",
            (Provider::Codex, _) => "hooks.json",
        })
    }

    /// The other configurations whose hooks could report the same session a second time.
    pub fn overlapping(&self, all: &[Self]) -> Vec<Self> {
        all.iter()
            .filter(|other| other.provider == self.provider && *other != self)
            .cloned()
            .collect()
    }
}

#[derive(Default)]
pub struct DiscoveryInput {
    pub home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
    pub explicit: Vec<(Provider, PathBuf)>,
    pub projects: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discovery {
    pub configurations: Vec<Configuration>,
    /// Providers with a folder that is there but cannot be used: access is denied, or it is a
    /// link. That is not the same as having no configuration.
    pub unreadable: BTreeSet<Provider>,
}

pub fn discover(input: &DiscoveryInput) -> Discovery {
    let mut discovered = BTreeSet::new();
    let mut unreadable = BTreeSet::new();
    let mut add =
        |provider, scope, path: &Path| match Configuration::from_directory(provider, scope, path) {
            Ok(config) => {
                discovered.insert(config);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => {
                unreadable.insert(provider);
            }
        };
    for (provider, leaf, custom) in [
        (Provider::Claude, ".claude", &input.claude_config_dir),
        (Provider::Codex, ".codex", &input.codex_home),
    ] {
        if let Some(home) = &input.home {
            add(provider, Scope::User, &home.join(leaf));
        }
        if let Some(dir) = custom {
            add(provider, Scope::User, dir);
        }
        for project in &input.projects {
            add(provider, Scope::Project, &project.join(leaf));
        }
    }
    for (provider, path) in &input.explicit {
        add(*provider, Scope::User, path);
    }
    Discovery {
        configurations: discovered.into_iter().collect(),
        unreadable,
    }
}
