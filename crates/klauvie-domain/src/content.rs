//! Bounded, sanitized text that a provider showed with a question or a permission request.
//!
//! Only fields documented by the provider's tool schema are read. Raw tool input, commands, file
//! contents and environment values never enter these types: every string passes [`ContentText`],
//! which removes control characters, hides values that look like secrets and caps the length.

/// At most this many questions are kept. Claude allows four, Codex three.
pub const MAX_QUESTIONS: usize = 4;
/// At most this many options per question are kept. Claude allows four, Codex three.
pub const MAX_OPTIONS: usize = 4;
pub const MAX_HEADER_BYTES: usize = 48;
pub const MAX_QUESTION_BYTES: usize = 400;
pub const MAX_LABEL_BYTES: usize = 120;
pub const MAX_OPTION_DESCRIPTION_BYTES: usize = 240;
pub const MAX_TOOL_BYTES: usize = 64;
pub const MAX_TARGET_BYTES: usize = 160;
pub const MAX_PROGRAM_BYTES: usize = 32;
pub const MAX_DETAIL_BYTES: usize = 200;
/// Upper bound for the text of one notification, proven below from the field limits.
pub const MAX_CONTENT_BYTES: usize = 8 * 1024;

const _: () = assert!(
    MAX_QUESTIONS
        * (MAX_HEADER_BYTES
            + MAX_QUESTION_BYTES
            + MAX_OPTIONS * (MAX_LABEL_BYTES + MAX_OPTION_DESCRIPTION_BYTES))
        <= MAX_CONTENT_BYTES
);
const _: () = assert!(
    MAX_TOOL_BYTES + MAX_TARGET_BYTES + MAX_PROGRAM_BYTES + MAX_DETAIL_BYTES <= MAX_CONTENT_BYTES
);

/// Replaces a value that looks like a secret. Language neutral, so it is never translated.
pub const REDACTED: &str = "•••";
const ELLIPSIS: char = '…';

/// Sanitized provider text: non-empty, at most its limit in bytes, without control characters
/// other than line breaks and without values that look like credentials.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContentText(String);

impl ContentText {
    /// Cleans `raw` and caps it at `max` bytes. Returns `None` for text that is empty after
    /// cleaning, and whether the text was shortened.
    pub fn bounded(raw: &str, max: usize) -> Option<(Self, bool)> {
        let clean = redact(&clean(raw));
        let clean = clean.trim();
        if clean.is_empty() || max < ELLIPSIS.len_utf8() + 1 {
            return None;
        }
        if clean.len() <= max {
            return Some((Self(clean.to_owned()), false));
        }
        let mut end = max - ELLIPSIS.len_utf8();
        while !clean.is_char_boundary(end) {
            end -= 1;
        }
        let mut short = clean[..end].trim_end().to_owned();
        if short.is_empty() {
            return None;
        }
        short.push(ELLIPSIS);
        Some((Self(short), true))
    }

    /// An identifier such as a tool or program name: ASCII letters, digits and `_.:-` only.
    pub fn identifier(raw: &str, max: usize) -> Option<Self> {
        let valid = !raw.is_empty()
            && raw.len() <= max
            && raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'));
        valid.then(|| Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: ContentText,
    pub description: Option<ContentText>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    header: Option<ContentText>,
    text: ContentText,
    options: Vec<QuestionOption>,
    multi_select: Option<bool>,
}

impl Question {
    /// Keeps at most [`MAX_OPTIONS`] options. Returns whether options were dropped.
    pub fn new(
        header: Option<ContentText>,
        text: ContentText,
        mut options: Vec<QuestionOption>,
        multi_select: Option<bool>,
    ) -> (Self, bool) {
        let dropped = options.len() > MAX_OPTIONS;
        options.truncate(MAX_OPTIONS);
        let question = Self {
            header,
            text,
            options,
            multi_select,
        };
        (question, dropped)
    }

    pub fn header(&self) -> Option<&ContentText> {
        self.header.as_ref()
    }

    pub fn text(&self) -> &ContentText {
        &self.text
    }

    pub fn options(&self) -> &[QuestionOption] {
        &self.options
    }

    /// `None` when the provider does not say whether several options may be chosen.
    pub fn multi_select(&self) -> Option<bool> {
        self.multi_select
    }
}

/// One to [`MAX_QUESTIONS`] questions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionSet {
    questions: Vec<Question>,
    truncated: bool,
}

impl QuestionSet {
    /// Keeps at most [`MAX_QUESTIONS`] questions; `None` when there is none.
    pub fn new(mut questions: Vec<Question>, truncated: bool) -> Option<Self> {
        if questions.is_empty() {
            return None;
        }
        let dropped = questions.len() > MAX_QUESTIONS;
        questions.truncate(MAX_QUESTIONS);
        Some(Self {
            questions,
            truncated: truncated || dropped,
        })
    }

    pub fn questions(&self) -> &[Question] {
        &self.questions
    }

    /// Some text or items were shortened or left out.
    pub fn truncated(&self) -> bool {
        self.truncated
    }
}

/// What a permission request would do, derived from the tool, never from its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PermissionOperation {
    Command,
    FileEdit,
    FileRead,
    Search,
    Other,
}

/// A safe summary of a permission request. It never holds the command, file contents,
/// environment values or a full path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionSummary {
    /// The provider's tool name, such as `Bash` or an MCP tool.
    pub tool: ContentText,
    pub operation: PermissionOperation,
    /// The file name, without its folders.
    pub target: Option<ContentText>,
    /// The program a command starts, such as `git`, without its arguments.
    pub program: Option<ContentText>,
    /// The provider's own short description of the request.
    pub detail: Option<ContentText>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttentionContent {
    Questions(QuestionSet),
    Permission(PermissionSummary),
}

impl AttentionContent {
    /// Whether this content can describe an attention of `kind`.
    pub fn describes(&self, kind: crate::AttentionKind) -> bool {
        matches!(
            (self, kind),
            (Self::Questions(_), crate::AttentionKind::Question)
                | (Self::Permission(_), crate::AttentionKind::Permission)
        )
    }
}

/// The final path component of `path`, for either separator.
pub fn file_name(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
}

/// The program a shell command starts: the first word after any `NAME=value` assignments, when
/// it is a plain name. Paths, quoted words and anything else yield `None`.
pub fn command_program(command: &str) -> Option<ContentText> {
    let word = command
        .split_whitespace()
        .find(|word| !word.contains('='))?;
    ContentText::identifier(word, MAX_PROGRAM_BYTES)
}

/// Removes control and bidirectional formatting characters. Tabs become spaces and line breaks
/// are kept as `\n`.
fn clean(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    text.push('\n');
                }
            }
            '\n' => text.push('\n'),
            '\t' => text.push(' '),
            '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{FEFF}' => {}
            c if c.is_control() => {}
            c => text.push(c),
        }
    }
    text
}

const SECRET_PREFIXES: &[&str] = &[
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "pk_live_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "xoxs-",
    "AKIA",
    "ASIA",
    "AIza",
    "eyJ",
    "npm_",
];

const SECRET_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "authorization",
    "credential",
    "private_key",
    "access_key",
];

/// Hides values that look like credentials. Whitespace is preserved; a private key block hides
/// the whole text.
fn redact(text: &str) -> String {
    if text.contains("PRIVATE KEY") {
        return REDACTED.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut hide_next = false;
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if rest.is_empty() {
            break;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        if hide_next {
            out.push_str(REDACTED);
            hide_next = false;
            continue;
        }
        let (redacted, next) = redact_word(word);
        hide_next = next;
        out.push_str(&redacted);
    }
    out
}

/// Returns the word with secrets hidden and whether the next word is a secret value.
fn redact_word(word: &str) -> (String, bool) {
    let core = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')'));
    if looks_like_token(core) {
        return (word.replace(core, REDACTED), false);
    }
    if let Some(at) = credentials_in_url(word) {
        let mut out = word.to_owned();
        out.replace_range(at, REDACTED);
        return (out, false);
    }
    for separator in ['=', ':'] {
        if let Some((key, value)) = core.split_once(separator)
            && secret_key(key)
        {
            if value.is_empty() {
                return (word.to_owned(), true);
            }
            let shown = format!("{key}{separator}{REDACTED}");
            return (word.replace(core, &shown), false);
        }
    }
    (word.to_owned(), false)
}

fn secret_key(key: &str) -> bool {
    let key = key.trim_start_matches(['-', '$']).to_ascii_lowercase();
    !key.is_empty() && SECRET_KEYS.iter().any(|secret| key.contains(secret))
}

fn looks_like_token(word: &str) -> bool {
    if word.len() >= 16
        && SECRET_PREFIXES
            .iter()
            .any(|prefix| word.starts_with(prefix))
    {
        return true;
    }
    word.len() >= 32
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-'))
        && word.bytes().any(|b| b.is_ascii_digit())
        && word.bytes().any(|b| b.is_ascii_alphabetic())
}

/// The `user:password` part of `scheme://user:password@host`.
fn credentials_in_url(word: &str) -> Option<std::ops::Range<usize>> {
    let start = word.find("://")? + 3;
    let host_end = word[start..]
        .find(['/', '?', '#'])
        .map_or(word.len(), |end| start + end);
    let at = word[start..host_end].rfind('@')? + start;
    (at > start).then_some(start..at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(raw: &str, max: usize) -> (String, bool) {
        let (text, short) = ContentText::bounded(raw, max).unwrap();
        (text.as_str().to_owned(), short)
    }

    #[test]
    fn cleaning_removes_control_and_bidi_characters_and_keeps_line_breaks() {
        assert_eq!(
            text("a\u{0007}b\r\nc\td\u{202E}e\u{2066}f", 100).0,
            "ab\nc def"
        );
        assert!(ContentText::bounded(" \u{0000}\t\n ", 100).is_none());
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary_with_an_ellipsis() {
        let (short, cut) = text(&"ğ".repeat(100), 21);
        assert!(cut);
        assert!(short.len() <= 21);
        assert!(short.ends_with('…'));
        assert_eq!(short.trim_end_matches('…'), "ğ".repeat(9));
        assert_eq!(text("exact", 5), ("exact".to_owned(), false));
    }

    #[test]
    fn values_that_look_like_secrets_are_hidden() {
        for (raw, expected) in [
            ("use sk-ant-abcdefghijklmnop now", "use ••• now"),
            ("token ghp_ABCDEFGHIJKLMNOPQRST", "token •••"),
            ("PASSWORD=hunter2 run", "PASSWORD=••• run"),
            ("--api-key=abc", "--api-key=•••"),
            ("password: hunter2", "password: •••"),
            ("\"secret\": \"x\"", "\"secret\": •••"),
            ("https://user:pw@example.com/x", "https://•••@example.com/x"),
            ("AKIAABCDEFGHIJKLMNOP", "•••"),
            ("abcdefghij0123456789abcdefghij0123", "•••"),
            ("-----BEGIN RSA PRIVATE KEY-----\nabc", "•••"),
        ] {
            assert_eq!(text(raw, 200).0, expected, "{raw}");
        }
        for plain in [
            "Which database should we use?",
            "Use the token bucket algorithm",
            "src/components/dashboard/SessionDrawer.tsx",
            "Ağ ayarlarını değiştir",
        ] {
            assert_eq!(text(plain, 200).0, plain);
        }
    }

    #[test]
    fn identifiers_accept_only_plain_names() {
        assert!(ContentText::identifier("mcp__server__tool", MAX_TOOL_BYTES).is_some());
        for bad in ["", "a b", "tool\n", "rm;ls", "x".repeat(65).as_str()] {
            assert!(
                ContentText::identifier(bad, MAX_TOOL_BYTES).is_none(),
                "{bad}"
            );
        }
    }

    #[test]
    fn command_program_skips_assignments_and_rejects_paths() {
        let program = |command| command_program(command).map(|p| p.as_str().to_owned());
        assert_eq!(program("git status --short"), Some("git".into()));
        assert_eq!(program("TOKEN=abc npm test"), Some("npm".into()));
        assert_eq!(program("C:\\tools\\x.exe --flag"), None);
        assert_eq!(program("'quoted' arg"), None);
        assert_eq!(program("   "), None);
    }

    #[test]
    fn file_name_drops_folders() {
        assert_eq!(file_name("C:\\work\\src\\main.rs"), Some("main.rs"));
        assert_eq!(file_name("/home/a/b.txt"), Some("b.txt"));
        assert_eq!(file_name("dir/"), None);
    }

    #[test]
    fn sets_and_questions_are_bounded() {
        let label = |s: &str| ContentText::bounded(s, MAX_LABEL_BYTES).unwrap().0;
        let options = (0..6)
            .map(|i| QuestionOption {
                label: label(&format!("Option {i}")),
                description: None,
            })
            .collect();
        let (question, dropped) = Question::new(None, label("Q"), options, None);
        assert!(dropped);
        assert_eq!(question.options().len(), MAX_OPTIONS);
        assert!(QuestionSet::new(Vec::new(), false).is_none());
        let set = QuestionSet::new(vec![question; 5], false).unwrap();
        assert_eq!(set.questions().len(), MAX_QUESTIONS);
        assert!(set.truncated());
    }
}
