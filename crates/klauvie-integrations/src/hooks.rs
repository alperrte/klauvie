use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use klauvie_domain::Provider;
use serde_json::{Value, json};

use crate::{Configuration, storage::read_optional};

const MARKER: &str = "Klauvie managed local hook v1";
const POWERSHELL_RELATIVE: &str = r"System32\WindowsPowerShell\v1.0\powershell.exe";
const CODEX_LAUNCH_ARGS: &str = " -NoLogo -NoProfile -NonInteractive -Command \"& '";
/// Seconds before a provider stops the hook. The hook itself gives up after half a second; the
/// rest is the shell that starts it.
const CLAUDE_TIMEOUT: u64 = 2;
/// Codex gets more: one second of PowerShell on an idle computer is normal, and with
/// the first limit of two seconds a live `SubagentStop` got lost while Codex waited just that long.
const CODEX_TIMEOUT: u64 = 10;
/// The limit Klauvie wrote first. An approved repair renews it.
const CODEX_SHORT_TIMEOUT: u64 = 2;
/// Events both providers document. `SubagentStart`, `SubagentStop`, `Interrupt` and
/// `SessionEnd` were added in KL-014G.3: a Repair adds them next to the existing groups.
const EVENTS: &[&str] = &[
    "Stop",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "SubagentStart",
    "SubagentStop",
    "Interrupt",
    "SessionEnd",
];
const CLAUDE_EVENTS: &[&str] = &[
    "Notification",
    "Elicitation",
    "ElicitationResult",
    "StopFailure",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Repair,
    Uninstall,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Unchanged,
    Updated { backup: Option<PathBuf> },
}

#[derive(Debug)]
pub enum HookError {
    ApprovalRequired,
    ConcurrentChange,
    ConflictingHook,
    InvalidSettings,
    InvalidForwarder,
    UnsafePath,
    UnsafePermissions,
    Io(io::Error),
}

impl From<io::Error> for HookError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for HookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ApprovalRequired => "hook change requires approval",
            Self::ConcurrentChange => "a configuration changed or is being edited",
            Self::ConflictingHook => "overlapping or modified managed hook",
            Self::InvalidSettings => "invalid hook settings",
            Self::InvalidForwarder => "invalid forwarder path",
            Self::UnsafePath => "unsafe configuration path",
            Self::UnsafePermissions => "unable to preserve configuration permissions",
            Self::Io(_) => "configuration I/O failed",
        })
    }
}

impl std::error::Error for HookError {}

/// The events a plan touches, so the consent question can name them. Other hooks never appear
/// here because a plan never changes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookChanges {
    /// Events that get a Klauvie hook they did not have.
    pub added: Vec<&'static str>,
    /// Events whose outdated Klauvie hook is replaced.
    pub updated: Vec<&'static str>,
    /// Events whose Klauvie hook is removed.
    pub removed: Vec<&'static str>,
}

struct Inspection {
    path: PathBuf,
    contents: Option<Vec<u8>>,
}

/// A read-only proposal. The caller must bind consent to this specific plan.
pub struct HookPlan {
    action: Action,
    target: Inspection,
    inspected: Vec<Inspection>,
    replacement: Option<Vec<u8>>,
    changes: HookChanges,
    renews_only_time_limit: bool,
}

impl HookPlan {
    /// A disposable panel test may create only one Stop hook in a fresh file.
    #[cfg(feature = "panel-validation")]
    pub fn prepare_panel_stop(
        configuration: &Configuration,
        forwarder: &Path,
    ) -> Result<Self, HookError> {
        let mut plan = Self::prepare(configuration, Action::Install, forwarder, &[])?;
        if plan.target.contents.is_some() {
            return Err(HookError::ConflictingHook);
        }
        let generated = parse_json(plan.replacement.as_deref())?;
        let stop = generated
            .pointer("/hooks/Stop")
            .ok_or(HookError::InvalidSettings)?;
        let mut replacement = serde_json::to_vec_pretty(&json!({ "hooks": { "Stop": stop } }))
            .map_err(|_| HookError::InvalidSettings)?;
        replacement.push(b'\n');
        plan.replacement = Some(replacement);
        plan.changes = HookChanges {
            added: vec!["Stop"],
            ..HookChanges::default()
        };
        Ok(plan)
    }

    pub fn prepare(
        configuration: &Configuration,
        action: Action,
        forwarder: &Path,
        overlapping: &[Configuration],
    ) -> Result<Self, HookError> {
        crate::storage::check_directory(&configuration.directory)?;
        let path = configuration.hooks_path();
        let contents = read_optional(&path)?;
        let mut current = parse_json(contents.as_deref())?;
        let inspected = if action == Action::Uninstall {
            Vec::new()
        } else {
            inspect_overlapping(configuration, overlapping)?
        };
        let command = if action == Action::Uninstall {
            None
        } else {
            Some(hook_group(configuration, forwarder)?)
        };
        let original = current.clone();
        let changes = edit(&mut current, configuration, action, command.as_ref())?;
        let renews_only_time_limit =
            original != current && with_current_time_limit(&original, configuration) == current;
        let replacement = if original == current {
            None
        } else {
            let mut bytes =
                serde_json::to_vec_pretty(&current).map_err(|_| HookError::InvalidSettings)?;
            bytes.push(b'\n');
            Some(bytes)
        };
        Ok(Self {
            action,
            target: Inspection { path, contents },
            inspected,
            replacement,
            changes,
            renews_only_time_limit,
        })
    }

    pub fn action(&self) -> Action {
        self.action
    }
    pub fn target(&self) -> &Path {
        &self.target.path
    }
    pub fn changes_file(&self) -> bool {
        self.replacement.is_some()
    }
    pub fn changes(&self) -> &HookChanges {
        &self.changes
    }
    /// The installed hooks already work; the plan only gives them the current time limit.
    pub(crate) fn renews_only_time_limit(&self) -> bool {
        self.renews_only_time_limit
    }
    /// The file exists, so applying the plan keeps a backup of it.
    pub fn keeps_backup(&self) -> bool {
        self.target.contents.is_some()
    }

    pub fn apply(self, user_approved: bool) -> Result<Change, HookError> {
        if !user_approved {
            return Err(HookError::ApprovalRequired);
        }
        let Some(bytes) = self.replacement else {
            return Ok(Change::Unchanged);
        };
        let backup = crate::storage::replace(
            &self.target.path,
            self.target.contents.as_deref(),
            &bytes,
            || {
                for source in &self.inspected {
                    if read_optional(&source.path)? != source.contents {
                        return Err(HookError::ConcurrentChange);
                    }
                }
                Ok(())
            },
        )?;
        Ok(Change::Updated { backup })
    }
}

/// What one configuration file says about Klauvie's hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookState {
    /// Not a single Klauvie hook, whatever else the file has.
    Absent,
    /// Every hook is there. An approved repair may still renew their time limit.
    Installed { time_limit_outdated: bool },
    /// Some are missing, outdated, changed or doubled, or the settings are not valid.
    Broken,
    /// The file could not be read, so nothing is known about it.
    Unreadable,
}

impl HookState {
    /// Reads only.
    pub fn read(
        configuration: &Configuration,
        forwarder: &Path,
        overlapping: &[Configuration],
    ) -> Self {
        // Another configuration's hooks do not count as this one's, so this comes first.
        let own = read_optional(&configuration.hooks_path())
            .and_then(|contents| contains_managed(&parse_json(contents.as_deref())?));
        let plan = match own {
            Ok(false) => return Self::Absent,
            Ok(true) => HookPlan::prepare(configuration, Action::Repair, forwarder, overlapping),
            Err(error) => Err(error),
        };
        match plan {
            Ok(plan) if !plan.changes_file() || plan.renews_only_time_limit() => Self::Installed {
                time_limit_outdated: plan.renews_only_time_limit(),
            },
            Err(HookError::Io(_)) => Self::Unreadable,
            Ok(_) | Err(_) => Self::Broken,
        }
    }
}

/// Whether an entry of this file starts exactly this forwarder, managed or changed by hand. Another
/// copy of Klauvie has its own forwarder, so its entries do not count. Reads only.
pub fn starts_forwarder(
    configuration: &Configuration,
    forwarder: &Path,
) -> Result<bool, HookError> {
    let Some(bytes) = read_optional(&configuration.hooks_path())? else {
        return Ok(false);
    };
    // Settings nobody can parse concern Klauvie only when they name its program.
    if !String::from_utf8_lossy(&bytes)
        .to_ascii_lowercase()
        .contains("klauvie-hook")
    {
        return Ok(false);
    }
    let comparable = |text: &str| text.replace('\\', "/").to_lowercase();
    let program = comparable(forwarder.to_str().ok_or(HookError::InvalidForwarder)?);
    let mut waiting = vec![parse_json(Some(&bytes))?];
    while let Some(value) = waiting.pop() {
        match value {
            Value::String(text) if comparable(&text).contains(&program) => return Ok(true),
            Value::Array(values) => waiting.extend(values),
            Value::Object(values) => waiting.extend(values.into_iter().map(|(_, value)| value)),
            _ => {}
        }
    }
    Ok(false)
}

pub(crate) fn parse_json(bytes: Option<&[u8]>) -> Result<Value, HookError> {
    let value = match bytes {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|_| HookError::InvalidSettings)?,
        None => json!({}),
    };
    if value.is_object() {
        Ok(value)
    } else {
        Err(HookError::InvalidSettings)
    }
}

fn inspect_overlapping(
    config: &Configuration,
    overlapping: &[Configuration],
) -> Result<Vec<Inspection>, HookError> {
    let mut paths = std::collections::BTreeSet::new();
    if config.provider == Provider::Codex {
        paths.insert(config.directory.join("config.toml"));
    } else if config.scope == crate::Scope::Project {
        paths.insert(config.directory.join("settings.json"));
    }
    for other in overlapping
        .iter()
        .filter(|other| other.provider == config.provider)
    {
        paths.insert(other.hooks_path());
        if other.provider == Provider::Codex {
            paths.insert(other.directory.join("config.toml"));
        }
    }
    paths.remove(&config.hooks_path());
    paths
        .into_iter()
        .map(|path| {
            let contents = read_optional(&path)?;
            if path.extension().is_some_and(|ext| ext == "toml") {
                if let Some(bytes) = &contents {
                    let source =
                        std::str::from_utf8(bytes).map_err(|_| HookError::InvalidSettings)?;
                    let config: toml::Table =
                        toml::from_str(source).map_err(|_| HookError::InvalidSettings)?;
                    if config.get("hooks").is_some_and(toml_has_managed_hook) {
                        return Err(HookError::ConflictingHook);
                    }
                }
            } else if contains_managed(&parse_json(contents.as_deref())?)? {
                return Err(HookError::ConflictingHook);
            }
            Ok(Inspection { path, contents })
        })
        .collect()
}

fn toml_has_managed_hook(value: &toml::Value) -> bool {
    match value {
        toml::Value::String(value) => value.to_ascii_lowercase().contains("klauvie-hook.exe"),
        toml::Value::Array(values) => values.iter().any(toml_has_managed_hook),
        toml::Value::Table(values) => values.values().any(toml_has_managed_hook),
        _ => false,
    }
}

fn contains_managed(doc: &Value) -> Result<bool, HookError> {
    let Some(hooks) = doc.get("hooks") else {
        return Ok(false);
    };
    let hooks = hooks.as_object().ok_or(HookError::InvalidSettings)?;
    Ok(hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .any(managed_marker))
}

fn managed_marker(group: &Value) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|hook| hook.get("statusMessage").and_then(Value::as_str) == Some(MARKER))
}

fn hook_group(config: &Configuration, forwarder: &Path) -> Result<Value, HookError> {
    let raw = forwarder_path(forwarder)?;
    if !safe_command_path(raw, config.provider) {
        return Err(HookError::InvalidForwarder);
    }
    let id = config.wire_id();
    let handler = match config.provider {
        Provider::Claude => {
            json!({"type":"command","command":format!("& '{raw}' claude --configuration {id}"),"shell":"powershell","timeout":CLAUDE_TIMEOUT,"onFailure":"continue","statusMessage":MARKER})
        }
        Provider::Codex => {
            let launcher = codex_launcher().ok_or(HookError::InvalidForwarder)?;
            json!({"type":"command","command":format!("{launcher}{raw}' codex --configuration {id}\""),"timeout":CODEX_TIMEOUT,"statusMessage":MARKER})
        }
    };
    Ok(json!({"hooks":[handler]}))
}

/// The path of an existing Klauvie forwarder.
pub(crate) fn forwarder_path(forwarder: &Path) -> Result<&str, HookError> {
    let raw = forwarder.to_str().ok_or(HookError::InvalidForwarder)?;
    if forwarder.is_file() && is_forwarder(forwarder) {
        Ok(raw)
    } else {
        Err(HookError::InvalidForwarder)
    }
}

pub(crate) fn is_forwarder(path: &Path) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("klauvie-hook.exe"))
}

pub(crate) fn safe_command_path(path: &str, provider: Provider) -> bool {
    !path.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '\'' | '"' | '‘' | '’' | '“' | '”' | '!' | '%' | '&' | '|' | '<' | '>' | '^'
            )
            || (provider == Provider::Codex && matches!(c, '$' | '`'))
    })
}

// An absolute program token works in both Codex shell forms without allowing
// cmd.exe to resolve a workspace-local powershell.exe.
pub(crate) fn codex_launcher() -> Option<String> {
    #[cfg(windows)]
    let system = {
        let path = PathBuf::from(std::env::var_os("SystemRoot")?).join(POWERSHELL_RELATIVE);
        if !path.is_absolute() || !path.is_file() {
            return None;
        }
        path.into_os_string().into_string().ok()?
    };
    #[cfg(not(windows))]
    let system = format!(r"C:\Windows\{POWERSHELL_RELATIVE}");
    system
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b":\\._-".contains(&byte))
        .then(|| format!("{system}{CODEX_LAUNCH_ARGS}"))
}

/// The same document with the current time limit on Klauvie's own hooks and nothing else changed.
fn with_current_time_limit(doc: &Value, config: &Configuration) -> Value {
    let limit = match config.provider {
        Provider::Claude => CLAUDE_TIMEOUT,
        Provider::Codex => CODEX_TIMEOUT,
    };
    let mut doc = doc.clone();
    doc.get_mut("hooks")
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|hooks| hooks.values_mut())
        .filter_map(Value::as_array_mut)
        .flatten()
        .filter(|group| owned_group(group, config))
        .filter_map(|group| group["hooks"][0].as_object_mut())
        .for_each(|handler| {
            handler.insert("timeout".into(), limit.into());
        });
    doc
}

fn owned_group(group: &Value, config: &Configuration) -> bool {
    let Some(map) = group.as_object() else {
        return false;
    };
    let Some(handlers) = map.get("hooks").and_then(Value::as_array) else {
        return false;
    };
    let [handler] = handlers.as_slice() else {
        return false;
    };
    let Some(path) = handler["command"].as_str() else {
        return false;
    };
    let id = config.wire_id();
    let path = match config.provider {
        Provider::Claude => path
            .strip_prefix("& '")
            .and_then(|s| s.strip_suffix(&format!("' claude --configuration {id}"))),
        Provider::Codex => codex_launcher()
            .and_then(|launcher| path.strip_prefix(&launcher))
            .and_then(|s| s.strip_suffix(&format!("' codex --configuration {id}\"")))
            .filter(|s| safe_command_path(s, Provider::Codex))
            .or_else(|| {
                // Retain exact v1 ownership so an approved repair can migrate it.
                path.strip_prefix('"')
                    .and_then(|s| s.strip_suffix(&format!("\" codex --configuration {id}")))
            }),
    };
    map.len() == 1
        && path.is_some_and(|path| {
            is_forwarder(Path::new(path))
                && handler["type"] == "command"
                && match config.provider {
                    Provider::Claude => {
                        handler.as_object().is_some_and(|h| h.len() == 6)
                            && handler["timeout"] == CLAUDE_TIMEOUT
                            && handler["shell"] == "powershell"
                            && handler["onFailure"] == "continue"
                    }
                    Provider::Codex => {
                        handler.as_object().is_some_and(|h| h.len() == 4)
                            && (handler["timeout"] == CODEX_TIMEOUT
                                || handler["timeout"] == CODEX_SHORT_TIMEOUT)
                    }
                }
        })
}

fn edit(
    doc: &mut Value,
    config: &Configuration,
    action: Action,
    desired: Option<&Value>,
) -> Result<HookChanges, HookError> {
    let mut changes = HookChanges::default();
    let root = doc.as_object_mut().ok_or(HookError::InvalidSettings)?;
    if desired.is_none() && !root.contains_key("hooks") {
        return Ok(changes);
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(HookError::InvalidSettings)?;
    let events = EVENTS.iter().chain(
        CLAUDE_EVENTS
            .iter()
            .filter(|_| config.provider == Provider::Claude),
    );
    for event in events {
        if desired.is_none() && !hooks.contains_key(*event) {
            continue;
        }
        let groups = hooks
            .entry(*event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or(HookError::InvalidSettings)?;
        let owned: Vec<_> = groups
            .iter()
            .enumerate()
            .filter(|(_, group)| managed_marker(group))
            .collect();
        let mut removed = false;
        match owned.as_slice() {
            [] => {
                if let Some(desired) = desired {
                    groups.push(desired.clone());
                    changes.added.push(event);
                }
            }
            [(index, current)] if owned_group(current, config) => {
                let index = *index;
                match (action, desired) {
                    (Action::Uninstall, _) => {
                        groups.remove(index);
                        changes.removed.push(event);
                        removed = true;
                    }
                    (_, Some(desired)) if *current == desired => {}
                    (Action::Repair, Some(desired)) => {
                        groups[index] = desired.clone();
                        changes.updated.push(event);
                    }
                    _ => return Err(HookError::ConflictingHook),
                }
            }
            _ => return Err(HookError::ConflictingHook),
        }
        if removed && groups.is_empty() {
            hooks.shift_remove(*event);
        }
    }
    Ok(changes)
}
