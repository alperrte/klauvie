//! Finding the one VS Code window a conversation belongs to and asking it to show that
//! conversation. The windows run Klauvie's own small extension (`apps/vscode-bridge`), and both
//! sides talk through short-lived files in a folder only this Windows user can open. Everything
//! read from there is untrusted: it is bounded, checked and never executed.
//!
//! The steps are types. [`Candidates`] can only be asked, only a clear answer makes a
//! [`ProvenWindow`], and only that can open anything. Guessing a window does not compile.

use std::{
    collections::hash_map::RandomState,
    fs::{self, File},
    hash::{BuildHasher, Hasher},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime},
};

use klauvie_domain::{Provider, SessionId, SessionKey, SessionTitle};
use serde_json::{Value, json};
use tokio::sync::oneshot;

const VERSION: u64 = 1;
const MAX_FILE_BYTES: u64 = 16 * 1024;
const MAX_WINDOWS: usize = 32;
const MAX_FOLDERS: usize = 16;
const MAX_CODEX_TABS: usize = 32;
/// The most conversations one reading asks about.
pub const MAX_CLAUDE_TITLES: usize = 24;
/// Per message, so that even long names fit into one answer.
const TITLES_PER_MESSAGE: usize = 8;
/// Every window can answer, so a few silent ones are enough to give up.
const MAX_TITLE_WINDOWS: usize = 3;
const WINDOWS: &str = "windows";
const REQUESTS: &str = "requests";
const REPLIES: &str = "replies";

/// How long a click may take. Nothing here runs without one.
#[derive(Debug, Clone, Copy)]
struct Waits {
    /// A window asks Claude Code which conversations run, which takes under a second.
    ask: Duration,
    /// The window waits up to six seconds for the focus before it gives up.
    open: Duration,
    poll: Duration,
    /// The extension accepts at most thirty seconds.
    lifetime: Duration,
}

const WAITS: Waits = Waits {
    ask: Duration::from_secs(8),
    open: Duration::from_secs(10),
    poll: Duration::from_millis(50),
    lifetime: Duration::from_secs(25),
};

/// Why no conversation was shown. In every case nothing was opened on a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowError {
    /// No open VS Code window has Klauvie's extension.
    NoBridge,
    /// Windows are open, but none of them with the conversation's project.
    NoWindow,
    /// The conversation runs in a terminal or in a window Klauvie cannot reach.
    Elsewhere,
    /// Several windows could be meant.
    Ambiguous,
    /// A window did not answer, so it is unknown which one is right.
    NoAnswer,
    /// The conversation's project is open, but the provider has no such conversation there.
    NotFound,
    /// The conversation runs nowhere, so it is unknown whether the provider still has it. Claude
    /// Code answers a link to an unknown conversation with a new, empty one.
    NotRunning,
    /// The right window did not come to the front.
    NotFocused,
    /// VS Code did not take the request.
    NotOpened,
    /// The conversation's ID has a form these editors do not use.
    Unsupported,
}

/// Which VS Code a window belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Stable,
    Insiders,
}

/// An open window as it described itself. The paths are untrusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorWindow {
    id: String,
    pub editor: Editor,
    pub workspace_file: Option<String>,
    pub folders: Vec<String>,
    claude: bool,
    codex: bool,
    codex_tabs: Vec<String>,
}

pub struct VsCodeBridge {
    folder: PathBuf,
    waits: Waits,
}

impl VsCodeBridge {
    /// `folder` is private to the user already; its parent is Klauvie's own sealed folder.
    pub fn open(folder: &Path) -> io::Result<Self> {
        for path in [
            folder.to_path_buf(),
            folder.join(WINDOWS),
            folder.join(REQUESTS),
            folder.join(REPLIES),
        ] {
            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            // A link could lead reads and writes somewhere else.
            if !fs::symlink_metadata(&path)?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
        }
        Ok(Self {
            folder: folder.to_path_buf(),
            waits: WAITS,
        })
    }

    /// Whether an open window with Klauvie's extension answers. Asks for nothing but the answer.
    /// Blocks for a few seconds when none does.
    pub fn answers(&self) -> bool {
        let Some(expires) = expires(self.waits.lifetime) else {
            return false;
        };
        let request = new_id();
        let windows = self.windows();
        let mut asked: Vec<Message<'_>> = windows
            .iter()
            .map(|window| Message::ask(&request, &window.id))
            .collect();
        // Without a conversation in it, the question for titles only says "are you there?".
        let content = json!({ "action": "titles", "sessions": [], "expires": expires });
        asked.retain(|message| self.send(message, content.clone()).is_ok());
        let deadline = Instant::now() + self.waits.ask;
        let answered = loop {
            let answered = asked.iter().any(|message| self.reply(message).is_some());
            if answered || asked.is_empty() || Instant::now() >= deadline {
                break answered;
            }
            thread::sleep(self.waits.poll);
        };
        for message in &asked {
            self.withdraw(message);
        }
        answered
    }

    /// The windows that could show the conversation. Asks and opens nothing.
    pub fn candidates(
        &self,
        session: &SessionKey,
        workspace: Option<&str>,
    ) -> Result<Candidates<'_>, ShowError> {
        if !is_id(session.session_id.as_str()) {
            return Err(ShowError::Unsupported);
        }
        let windows = self.windows();
        if windows.is_empty() {
            return Err(ShowError::NoBridge);
        }
        let windows = match session.provider {
            // The windows themselves know their conversations, whatever folder they run in.
            Provider::Claude => windows
                .into_iter()
                .filter(|window| window.claude && !window.folders.is_empty())
                .collect(),
            Provider::Codex => codex_windows(windows, &session.session_id, workspace),
        };
        if windows.is_empty() {
            return Err(ShowError::NoWindow);
        }
        Ok(Candidates {
            bridge: self,
            session: session.clone(),
            workspace: workspace.map(parts),
            windows,
        })
    }

    /// The names Claude Code shows for these conversations, from any open window. One without a
    /// name is left out, and so is everything when no window answers. Opens nothing.
    fn claude_titles(&self, sessions: &[SessionKey]) -> Vec<(SessionKey, SessionTitle)> {
        let sessions: Vec<&SessionKey> = sessions
            .iter()
            .filter(|key| key.provider == Provider::Claude && is_id(key.session_id.as_str()))
            .take(MAX_CLAUDE_TITLES)
            .collect();
        if sessions.is_empty() {
            return Vec::new();
        }
        let mut windows = self
            .windows()
            .into_iter()
            .filter(|window| window.claude)
            .take(MAX_TITLE_WINDOWS);
        let mut window = windows.next();
        let mut titles = Vec::new();
        for asked in sessions.chunks(TITLES_PER_MESSAGE) {
            while let Some(current) = &window {
                if let Some(found) = self.ask_titles(current, asked) {
                    titles.extend(found);
                    break;
                }
                window = windows.next();
            }
        }
        titles
    }

    /// None when the window does not answer. Its record stays: a slow window is still one that
    /// "Go to session" can use, and that question clears up what is left of an ended one.
    fn ask_titles(
        &self,
        window: &EditorWindow,
        asked: &[&SessionKey],
    ) -> Option<Vec<(SessionKey, SessionTitle)>> {
        let request = new_id();
        let message = Message::ask(&request, &window.id);
        let ids: Vec<&str> = asked.iter().map(|key| key.session_id.as_str()).collect();
        let content = json!({
            "action": "titles",
            "sessions": ids,
            "expires": expires(self.waits.lifetime)?,
        });
        self.send(&message, content).ok()?;
        let deadline = Instant::now() + self.waits.ask;
        let reply = loop {
            if let Some(reply) = self.reply(&message) {
                break reply;
            }
            if Instant::now() >= deadline {
                self.withdraw(&message);
                return None;
            }
            thread::sleep(self.waits.poll);
        };
        if reply["state"].as_str() != Some("titles") {
            return None;
        }
        let answers = reply["titles"].as_array()?;
        // Only what was asked for counts, whatever else the answer contains.
        let title = |key: &SessionKey| {
            let answer = answers
                .iter()
                .find(|answer| answer["session"].as_str() == Some(key.session_id.as_str()))?;
            SessionTitle::new(answer["title"].as_str()?)
        };
        Some(
            asked
                .iter()
                .filter_map(|key| Some(((*key).clone(), title(key)?)))
                .collect(),
        )
    }

    fn windows(&self) -> Vec<EditorWindow> {
        let Ok(entries) = fs::read_dir(self.folder.join(WINDOWS)) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name();
                let id = name.to_str()?.strip_suffix(".json")?;
                if !is_id(id) {
                    return None;
                }
                window(&read_json(&self.record(id))?, id)
            })
            .take(MAX_WINDOWS)
            .collect()
    }

    fn record(&self, window: &str) -> PathBuf {
        self.folder.join(WINDOWS).join(format!("{window}.json"))
    }

    fn send(&self, message: &Message<'_>, mut content: Value) -> io::Result<()> {
        content["version"] = VERSION.into();
        content["request"] = message.request.into();
        content["window"] = message.window.into();
        let path = message.path(&self.folder, REQUESTS);
        let temporary = path.with_extension("json.tmp");
        // The window sees the whole file or none.
        fs::write(&temporary, content.to_string())?;
        fs::rename(&temporary, &path).inspect_err(|_| {
            // Best effort: the next window to start removes leftovers.
            let _ = fs::remove_file(&temporary);
        })
    }

    /// The answer to a message, once there is one. It is removed with the reading.
    fn reply(&self, message: &Message<'_>) -> Option<Value> {
        let path = message.path(&self.folder, REPLIES);
        if !path.exists() {
            return None;
        }
        let reply = read_json(&path);
        let _ = fs::remove_file(&path);
        let reply = reply?;
        let own = reply["version"].as_u64() == Some(VERSION)
            && reply["request"].as_str() == Some(message.request)
            && reply["window"].as_str() == Some(message.window);
        own.then_some(reply)
    }

    fn answer(&self, message: &Message<'_>) -> Option<Answer> {
        Answer::parse(&self.reply(message)?)
    }

    /// Takes a message back that nobody picked up, together with a late answer.
    fn withdraw(&self, message: &Message<'_>) {
        for side in [REQUESTS, REPLIES] {
            // Usually already gone, which is the point.
            let _ = fs::remove_file(message.path(&self.folder, side));
        }
    }
}

/// When a message sent now stops being valid, in Unix milliseconds.
fn expires(lifetime: Duration) -> Option<u64> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    u64::try_from(now.saturating_add(lifetime).as_millis()).ok()
}

/// A reading of Claude Code's conversation names, on a thread of its own because it waits for
/// a window. It changes nothing, so dropping it needs no clean-up beyond ignoring the outcome.
pub struct ClaudeTitleRead {
    outcome: oneshot::Receiver<Vec<(SessionKey, SessionTitle)>>,
}

impl ClaudeTitleRead {
    /// Only the first [`MAX_CLAUDE_TITLES`] sessions are asked about.
    pub fn start(bridge: VsCodeBridge, sessions: Vec<SessionKey>) -> io::Result<Self> {
        let (send, outcome) = oneshot::channel();
        thread::Builder::new()
            .name("klauvie-claude-titles".into())
            .spawn(move || {
                // Nobody listening means the reading was dropped.
                let _ = send.send(bridge.claude_titles(&sessions));
            })?;
        Ok(Self { outcome })
    }

    /// Cancel-safe: an unfinished wait loses nothing.
    pub async fn finished(&mut self) -> Vec<(SessionKey, SessionTitle)> {
        (&mut self.outcome).await.unwrap_or_default()
    }
}

/// Windows that may be the right one. Nothing can be opened with them.
pub struct Candidates<'a> {
    bridge: &'a VsCodeBridge,
    session: SessionKey,
    /// Where the conversation works, as path parts.
    workspace: Option<Vec<String>>,
    windows: Vec<EditorWindow>,
}

impl<'a> Candidates<'a> {
    /// Asks every candidate whether the conversation is its own. Blocks for up to eight seconds.
    pub fn ask(self) -> Result<ProvenWindow<'a>, ShowError> {
        let waits = self.bridge.waits;
        let request = new_id();
        let content = json!({
            "action": "show",
            "provider": match self.session.provider {
                Provider::Claude => "claude",
                Provider::Codex => "codex",
            },
            "session": self.session.session_id.as_str(),
            "expires": expires(waits.lifetime).ok_or(ShowError::NoAnswer)?,
        });
        for window in &self.windows {
            let sent = self
                .bridge
                .send(&Message::ask(&request, &window.id), content.clone());
            if sent.is_err() {
                for window in &self.windows {
                    self.bridge.withdraw(&Message::ask(&request, &window.id));
                }
                return Err(ShowError::NoAnswer);
            }
        }
        let mut answers: Vec<Option<Answer>> = vec![None; self.windows.len()];
        let deadline = Instant::now() + waits.ask;
        loop {
            let mut waiting = false;
            for (window, answer) in self.windows.iter().zip(&mut answers) {
                if answer.is_none() {
                    *answer = self.bridge.answer(&Message::ask(&request, &window.id));
                    waiting |= answer.is_none() && self.bridge.record(&window.id).exists();
                }
            }
            if !waiting || Instant::now() >= deadline {
                break;
            }
            thread::sleep(waits.poll);
        }
        // Another window removes the records of ended ones when it is asked, so a record that
        // vanished meanwhile belonged to no open window and leaves no doubt behind.
        let mut open = Vec::new();
        for (window, answer) in self.windows.into_iter().zip(answers) {
            if answer.is_none() {
                self.bridge.withdraw(&Message::ask(&request, &window.id));
                let record = self.bridge.record(&window.id);
                if !record.exists() {
                    continue;
                }
                // An open window writes its record again the next time it is used.
                let _ = fs::remove_file(record);
            }
            open.push((window, answer));
        }
        let window = decide(open, self.workspace.as_deref())?;
        Ok(ProvenWindow {
            bridge: self.bridge,
            request,
            window,
        })
    }
}

/// The one window the conversation belongs to. Only [`Candidates::ask`] makes one.
pub struct ProvenWindow<'a> {
    bridge: &'a VsCodeBridge,
    request: String,
    window: EditorWindow,
}

impl std::fmt::Debug for ProvenWindow<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProvenWindow(..)")
    }
}

impl ProvenWindow<'_> {
    /// What the caller needs to bring the window to the front, which comes before `open`.
    pub fn window(&self) -> &EditorWindow {
        &self.window
    }

    /// Lets the window show the conversation. It does so only while it has the focus, because
    /// VS Code gives a link to the focused window. Blocks for up to ten seconds.
    pub fn open(self) -> Result<(), ShowError> {
        let message = Message::go(&self.request, &self.window.id);
        let waits = self.bridge.waits;
        self.bridge
            .send(&message, json!({}))
            .map_err(|_| ShowError::NoAnswer)?;
        let deadline = Instant::now() + waits.open;
        loop {
            match self.bridge.answer(&message) {
                Some(Answer::Opened) => return Ok(()),
                Some(Answer::Refused(error)) => return Err(error),
                Some(Answer::Ready { .. }) => return Err(ShowError::NotOpened),
                None if Instant::now() >= deadline => {
                    self.bridge.withdraw(&message);
                    // The window is known by now. VS Code may be asking the user whether the
                    // provider may open the link, and it waits for that as long as it takes.
                    return Err(ShowError::NotOpened);
                }
                None => thread::sleep(waits.poll),
            }
        }
    }
}

struct Message<'a> {
    request: &'a str,
    window: &'a str,
    kind: &'static str,
}

impl<'a> Message<'a> {
    fn ask(request: &'a str, window: &'a str) -> Self {
        Self {
            request,
            window,
            kind: "ask",
        }
    }

    fn go(request: &'a str, window: &'a str) -> Self {
        Self {
            request,
            window,
            kind: "go",
        }
    }

    fn path(&self, folder: &Path, side: &str) -> PathBuf {
        folder.join(side).join(format!(
            "{}.{}.{}.json",
            self.request, self.window, self.kind
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// `held`: the window itself runs or shows the conversation right now.
    Ready {
        held: bool,
    },
    Opened,
    Refused(ShowError),
}

impl Answer {
    fn parse(reply: &Value) -> Option<Self> {
        Some(match reply["state"].as_str()? {
            "ready" => Self::Ready {
                held: reply["held"].as_bool()?,
            },
            "opened" => Self::Opened,
            "refused" => Self::Refused(match reply["reason"].as_str()? {
                "elsewhere" => ShowError::Elsewhere,
                // Without the provider's extension the window has no conversations.
                "notFound" | "noExtension" => ShowError::NotFound,
                "notRunning" => ShowError::NotRunning,
                "unverified" => ShowError::NoAnswer,
                "notFocused" => ShowError::NotFocused,
                "notOpened" => ShowError::NotOpened,
                _ => return None,
            }),
            _ => return None,
        })
    }
}

/// Exactly one window, or the reason why there is none. A doubt about any window counts.
///
/// A window looks for a conversation in its first folder only. So the conversation is gone when
/// the window with its own project did not find it; other windows only show that it is not theirs.
fn decide(
    answers: Vec<(EditorWindow, Option<Answer>)>,
    workspace: Option<&[String]>,
) -> Result<EditorWindow, ShowError> {
    let (mut held, mut ready) = (Vec::new(), Vec::new());
    let (mut elsewhere, mut unknown) = (false, false);
    let (mut closed, mut searched) = (false, false);
    for (window, answer) in answers {
        match answer {
            Some(Answer::Ready { held: true }) => held.push(window),
            Some(Answer::Ready { held: false }) => ready.push(window),
            Some(Answer::Refused(ShowError::Elsewhere)) => elsewhere = true,
            Some(Answer::Refused(ShowError::NotRunning)) => closed = true,
            Some(Answer::Refused(ShowError::NotFound)) => {
                let folder = window.folders.first().map(|folder| parts(folder));
                searched |= folder.is_some() && folder.as_deref() == workspace;
            }
            _ => unknown = true,
        }
    }
    let mut possible = if !held.is_empty() {
        held
    } else if elsewhere {
        return Err(ShowError::Elsewhere);
    } else if unknown {
        return Err(ShowError::NoAnswer);
    } else {
        ready
    };
    match (possible.pop(), possible.is_empty()) {
        (Some(window), true) => Ok(window),
        (Some(_), false) => Err(ShowError::Ambiguous),
        (None, _) if closed => Err(ShowError::NotRunning),
        (None, _) if searched => Err(ShowError::NotFound),
        (None, _) => Err(ShowError::NoWindow),
    }
}

/// The windows with the conversation in an editor tab. Without one, those whose folder is the
/// nearest to where the conversation works, because the side panel does not say what it shows.
fn codex_windows(
    windows: Vec<EditorWindow>,
    session: &SessionId,
    workspace: Option<&str>,
) -> Vec<EditorWindow> {
    let (showing, others): (Vec<_>, Vec<_>) = windows
        .into_iter()
        .filter(|window| window.codex)
        .partition(|window| window.codex_tabs.iter().any(|tab| *tab == session.as_str()));
    if !showing.is_empty() {
        return showing;
    }
    let Some(workspace) = workspace.map(parts) else {
        return Vec::new();
    };
    let distances: Vec<(EditorWindow, usize)> = others
        .into_iter()
        .filter_map(|window| {
            let nearest = window
                .folders
                .iter()
                .map(|folder| parts(folder))
                .filter(|folder| !folder.is_empty() && workspace.starts_with(folder))
                .map(|folder| folder.len())
                .max()?;
            Some((window, nearest))
        })
        .collect();
    let nearest = distances.iter().map(|(_, length)| *length).max();
    distances
        .into_iter()
        .filter(|(_, length)| Some(*length) == nearest)
        .map(|(window, _)| window)
        .collect()
}

/// A Windows path for comparing: `\\?\C:\Work\` and `c:/work` are the same place.
fn parts(path: &str) -> Vec<String> {
    let path = path.replace('/', "\\");
    path.strip_prefix(r"\\?\")
        .unwrap_or(&path)
        .split('\\')
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn window(record: &Value, id: &str) -> Option<EditorWindow> {
    if record["version"].as_u64() != Some(VERSION) || record["window"].as_str() != Some(id) {
        return None;
    }
    let texts = |name: &str, most: usize| -> Option<Vec<String>> {
        let values = record[name].as_array()?;
        if values.len() > most {
            return None;
        }
        values
            .iter()
            .map(|value| value.as_str().map(str::to_owned))
            .collect()
    };
    let providers = texts("providers", 2)?;
    Some(EditorWindow {
        id: id.to_owned(),
        editor: match record["scheme"].as_str()? {
            "vscode" => Editor::Stable,
            "vscode-insiders" => Editor::Insiders,
            _ => return None,
        },
        workspace_file: match &record["workspaceFile"] {
            Value::Null => None,
            file => Some(file.as_str()?.to_owned()),
        },
        folders: texts("folders", MAX_FOLDERS)?,
        claude: providers.iter().any(|provider| provider == "claude"),
        codex: providers.iter().any(|provider| provider == "codex"),
        codex_tabs: texts("codexTabs", MAX_CODEX_TABS)?,
    })
}

/// A small ordinary file with one JSON object. A link or a large file is not read.
fn read_json(path: &Path) -> Option<Value> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    serde_json::from_str(&text).ok().filter(Value::is_object)
}

/// A lower-case UUID, the form of every ID in these messages.
fn is_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

/// Unique, so no answer to an earlier question fits. It is no secret: whoever can read the
/// folder can read the message as well.
fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let half = || {
        // Every `RandomState` has keys of its own, seeded by the system.
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(count);
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    let hex = format!("{:016x}{:016x}", half(), half());
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

#[cfg(test)]
mod tests;
