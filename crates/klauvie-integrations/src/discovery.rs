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
}

#[derive(Default)]
pub struct DiscoveryInput {
    pub home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
    pub explicit: Vec<(Provider, PathBuf)>,
    pub projects: Vec<PathBuf>,
}

pub fn discover(input: &DiscoveryInput) -> Vec<Configuration> {
    let mut discovered = BTreeSet::new();
    let mut add = |provider, scope, path: &Path| {
        if let Ok(config) = Configuration::from_directory(provider, scope, path) {
            discovered.insert(config);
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
    discovered.into_iter().collect()
}
