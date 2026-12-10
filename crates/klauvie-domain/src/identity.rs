use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Provider {
    Claude,
    Codex,
}

/// Identifiers are opaque, case-sensitive and limited by UTF-8 byte length.
pub const MAX_IDENTIFIER_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidIdentifier {
    Blank,
    TooLong,
    ControlCharacter,
}

impl fmt::Display for InvalidIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => f.write_str("identifier is blank"),
            Self::TooLong => f.write_str("identifier is too long"),
            Self::ControlCharacter => f.write_str("identifier contains a control character"),
        }
    }
}

impl std::error::Error for InvalidIdentifier {}

macro_rules! identifier {
    ($type:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $type(Box<str>);

        impl $type {
            pub fn new(value: &str) -> Result<Self, InvalidIdentifier> {
                if value.len() > MAX_IDENTIFIER_BYTES {
                    return Err(InvalidIdentifier::TooLong);
                }
                if value.chars().any(char::is_control) {
                    return Err(InvalidIdentifier::ControlCharacter);
                }
                if value.trim().is_empty() {
                    return Err(InvalidIdentifier::Blank);
                }
                Ok(Self(value.into()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

identifier!(SessionId);
identifier!(ConfigurationId);
identifier!(WorkspaceId);
identifier!(ProviderEventId);
// A provider turn (one user prompt and the agent's work on it): opaque, never an event ID.
identifier!(TurnId);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionKey {
    pub provider: Provider,
    pub session_id: SessionId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_ids_without_echoing_them() {
        assert_eq!(SessionId::new(""), Err(InvalidIdentifier::Blank));
        assert_eq!(SessionId::new("   "), Err(InvalidIdentifier::Blank));
        assert_eq!(
            SessionId::new("bad\u{1b}id"),
            Err(InvalidIdentifier::ControlCharacter)
        );
        assert_eq!(
            SessionId::new(&"é".repeat(257)),
            Err(InvalidIdentifier::TooLong)
        );
        assert!(SessionId::new(&"é".repeat(256)).is_ok());
    }

    #[test]
    fn keeps_opaque_ids_verbatim_and_namespaces_sessions_by_provider() {
        let session_id = SessionId::new("Opaque-ID").unwrap();
        assert_eq!(session_id.as_str(), "Opaque-ID");
        assert_ne!(session_id, SessionId::new("opaque-id").unwrap());
        let claude = SessionKey {
            provider: Provider::Claude,
            session_id: session_id.clone(),
        };
        let codex = SessionKey {
            provider: Provider::Codex,
            session_id,
        };
        assert_ne!(claude, codex);
    }
}
