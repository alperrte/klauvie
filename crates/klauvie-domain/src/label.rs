//! What the user calls a session. Providers give no reliable session title through hooks, so a
//! session is "Session 3" of its project until the user renames it. Both values belong to the
//! user's data, never to a provider snapshot: no provider event can set or change them.

use std::fmt;

use crate::WorkspaceId;

/// The longest session name, in characters.
pub const MAX_SESSION_NAME_CHARS: usize = 64;

/// A name the user gave a session: trimmed, 1..=64 characters, no control or bidirectional
/// formatting characters (those could make the name display as something it is not).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionName(Box<str>);

impl SessionName {
    pub fn new(value: &str) -> Option<Self> {
        let value = value.trim();
        let valid = !value.is_empty()
            && value.chars().count() <= MAX_SESSION_NAME_CHARS
            && value
                .chars()
                .all(|c| !c.is_control() && !is_bidi_control(c));
        valid.then(|| Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// The user-facing label of a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionLabel {
    /// "Session N" within its project, assigned once in first-seen order. None only before
    /// storage has saved the session.
    pub ordinal: Option<u32>,
    /// The user's own name, which wins over the number.
    pub name: Option<SessionName>,
}

/// The key that groups sessions into one project: the same folder gives the same key. Separators
/// are unified, trailing separators dropped and ASCII letters lowered, because Windows paths are
/// case-insensitive. Two folders with the same last name stay two projects.
pub fn project_key(workspace: &WorkspaceId) -> String {
    let unified = workspace.as_str().replace('/', "\\");
    let trimmed = unified.trim_end_matches('\\');
    let kept = if trimmed.is_empty() {
        unified.as_str()
    } else {
        trimmed
    };
    kept.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_bounded_and_free_of_formatting_tricks() {
        assert_eq!(
            SessionName::new("  Refactor  ").unwrap().as_str(),
            "Refactor"
        );
        assert_eq!(
            SessionName::new("Çalışma notları").unwrap().as_str(),
            "Çalışma notları"
        );
        assert!(SessionName::new("").is_none());
        assert!(SessionName::new("   ").is_none());
        assert!(SessionName::new("a\nb").is_none());
        assert!(SessionName::new("evil\u{202E}txt").is_none());
        assert!(SessionName::new("\u{2066}x").is_none());
        let longest = "ş".repeat(MAX_SESSION_NAME_CHARS);
        assert!(SessionName::new(&longest).is_some());
        assert!(SessionName::new(&format!("{longest}x")).is_none());
    }

    #[test]
    fn project_keys_join_the_same_folder_and_keep_namesakes_apart() {
        let key = |path: &str| project_key(&WorkspaceId::new(path).unwrap());
        assert_eq!(key(r"C:\Work\App"), key("c:/work/app/"));
        assert_eq!(key(r"C:\Work\App\\"), r"c:\work\app");
        assert_ne!(key(r"C:\Work\App"), key(r"D:\Clients\App"));
        assert_eq!(key("/"), r"\");
    }
}
