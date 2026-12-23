//! Claude Code's status line input. Only the session, its title and the plan limits are read;
//! the paths, model, cost and context fields of the same document are dropped while parsing.

use std::time::{Duration, SystemTime};

use klauvie_domain::{
    ConfigurationId, SessionId, SessionTitle, UsagePeriod, UsageWindow, UsedShare,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{MAX_HOOK_BYTES, ParseError, configuration_from_argument};

/// The largest status report the forwarder sends. It must fit one local IPC message.
pub const MAX_STATUS_BYTES: usize = 2048;
/// The longest status line command of the user's own that Klauvie passes the document on to.
const MAX_PREVIOUS_BYTES: usize = 4096;

/// One limit as the session last saw it. The receiver checks the time against its own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusLimit {
    pub used: UsedShare,
    /// Seconds since the Unix epoch.
    pub resets_at: Option<u64>,
}

/// What a session's status line says about the session and its plan. An absent field was not
/// reported; it never means zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    pub session: SessionId,
    pub configuration: Option<ConfigurationId>,
    pub title: Option<SessionTitle>,
    pub five_hours: Option<StatusLimit>,
    pub week: Option<StatusLimit>,
}

impl StatusReport {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.five_hours.is_none() && self.week.is_none()
    }

    /// The limits that can be current at `read_at`. One whose reset time has passed or lies
    /// too far ahead is left out.
    pub fn windows(&self, read_at: SystemTime) -> Vec<UsageWindow> {
        [
            (UsagePeriod::FIVE_HOURS, self.five_hours),
            (UsagePeriod::WEEK, self.week),
        ]
        .into_iter()
        .filter_map(|(period, limit)| {
            let limit = limit?;
            let resets_at = match limit.resets_at {
                Some(seconds) => {
                    Some(SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))?)
                }
                None => None,
            };
            UsageWindow::new(period, limit.used, resets_at, read_at)
        })
        .collect()
    }
}

/// Reads the documented fields. A limit or title with an unexpected shape loses only itself.
pub fn parse_status_line(json: &[u8]) -> Result<StatusReport, ParseError> {
    #[derive(Deserialize)]
    struct Payload {
        session_id: String,
        session_name: Option<Value>,
        rate_limits: Option<Value>,
    }
    if json.len() > MAX_HOOK_BYTES {
        return Err(ParseError::Oversized);
    }
    require_object(json)?;
    let payload: Payload = serde_json::from_slice(json).map_err(|_| ParseError::InvalidPayload)?;
    let limit = |name: &str| {
        let window = payload.rate_limits.as_ref()?.get(name)?;
        let resets_at = match window.get("resets_at") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_u64()?),
        };
        Some(StatusLimit {
            used: UsedShare::from_percent(window.get("used_percentage")?.as_f64()?)?,
            resets_at,
        })
    };
    Ok(StatusReport {
        session: SessionId::new(&payload.session_id).map_err(|_| ParseError::InvalidPayload)?,
        configuration: None,
        title: payload
            .session_name
            .as_ref()
            .and_then(Value::as_str)
            .and_then(SessionTitle::new),
        five_hours: limit("five_hour"),
        week: limit("seven_day"),
    })
}

/// The user's own status line command as one command-line argument. Hexadecimal needs no quoting
/// in any shell, and keeping it in the settings file itself means removing Klauvie's entry can
/// always restore it. None when it is empty or too long to pass on.
pub fn encode_previous_command(command: &str) -> Option<String> {
    use std::fmt::Write;
    if command.trim().is_empty() || command.len() > MAX_PREVIOUS_BYTES {
        return None;
    }
    let mut argument = String::with_capacity(command.len() * 2);
    for byte in command.bytes() {
        write!(argument, "{byte:02x}").ok()?;
    }
    Some(argument)
}

/// The exact command [`encode_previous_command`] was given.
pub fn decode_previous_command(argument: &str) -> Option<String> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    if argument.len() > MAX_PREVIOUS_BYTES * 2 || !argument.len().is_multiple_of(2) {
        return None;
    }
    let bytes = argument
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[high, low]| Some(digit(*high)? << 4 | digit(*low)?))
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes)
        .ok()
        .filter(|command| !command.trim().is_empty())
}

/// The wire form. The single `status` key keeps it apart from a hook observation, whose decoder
/// refuses unknown keys just as this one does.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    status: WireStatus,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireStatus {
    session: String,
    configuration: Option<String>,
    title: Option<String>,
    five_hours: Option<WireLimit>,
    week: Option<WireLimit>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireLimit {
    /// Hundredths of a percent.
    used: u16,
    resets_at: Option<u64>,
}

impl From<StatusLimit> for WireLimit {
    fn from(limit: StatusLimit) -> Self {
        Self {
            used: limit.used.hundredths(),
            resets_at: limit.resets_at,
        }
    }
}

impl WireLimit {
    fn validate(self) -> Result<StatusLimit, ParseError> {
        Ok(StatusLimit {
            used: UsedShare::from_hundredths(self.used).ok_or(ParseError::InvalidPayload)?,
            resets_at: self.resets_at,
        })
    }
}

pub fn encode_status(report: &StatusReport) -> Result<Vec<u8>, ParseError> {
    let bytes = serde_json::to_vec(&Envelope {
        status: WireStatus {
            session: report.session.as_str().to_owned(),
            configuration: report
                .configuration
                .as_ref()
                .map(|id| id.as_str().to_owned()),
            title: report.title.as_ref().map(|title| title.as_str().to_owned()),
            five_hours: report.five_hours.map(WireLimit::from),
            week: report.week.map(WireLimit::from),
        },
    })
    .map_err(|_| ParseError::InvalidPayload)?;
    if bytes.len() > MAX_STATUS_BYTES {
        return Err(ParseError::Oversized);
    }
    Ok(bytes)
}

/// Validates every field again: the sender is another process.
pub fn decode_status(bytes: &[u8]) -> Result<StatusReport, ParseError> {
    if bytes.len() > MAX_STATUS_BYTES {
        return Err(ParseError::Oversized);
    }
    require_object(bytes)?;
    let Envelope { status } =
        serde_json::from_slice(bytes).map_err(|_| ParseError::InvalidPayload)?;
    Ok(StatusReport {
        session: SessionId::new(&status.session).map_err(|_| ParseError::InvalidPayload)?,
        configuration: status
            .configuration
            .as_deref()
            .map(|id| configuration_from_argument(id).ok_or(ParseError::InvalidPayload))
            .transpose()?,
        title: status
            .title
            .as_deref()
            .map(|title| SessionTitle::new(title).ok_or(ParseError::InvalidPayload))
            .transpose()?,
        five_hours: status.five_hours.map(WireLimit::validate).transpose()?,
        week: status.week.map(WireLimit::validate).transpose()?,
    })
}

/// Serde would also read a struct from an array.
fn require_object(json: &[u8]) -> Result<(), ParseError> {
    if json.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{') {
        Ok(())
    } else {
        Err(ParseError::InvalidPayload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn read_at() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    #[test]
    fn only_the_session_title_and_limits_leave_the_status_document() {
        let json = br#"{
            "session_id": "s-1", "session_name": "Fix the parser",
            "cwd": "C:\\secret\\folder", "transcript_path": "C:\\secret\\t.jsonl",
            "model": {"id": "m"}, "cost": {"total_cost_usd": 4.2},
            "rate_limits": {
                "five_hour": {"used_percentage": 23.5, "resets_at": 1800003600},
                "seven_day": {"used_percentage": 41, "resets_at": 1800100000},
                "spend_limit": {"used_percentage": 99, "resets_at": 1800100000}
            }
        }"#;
        let mut report = parse_status_line(json).unwrap();
        assert_eq!(
            report.title.as_ref().map(SessionTitle::as_str),
            Some("Fix the parser")
        );
        report.configuration = configuration_from_argument(ID);
        let bytes = encode_status(&report).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        for dropped in ["secret", "cost", "model", "spend", "99"] {
            assert!(!text.contains(dropped), "{dropped} was forwarded");
        }
        assert_eq!(decode_status(&bytes), Ok(report.clone()));
        let windows = report.windows(read_at());
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].period, UsagePeriod::FIVE_HOURS);
        assert_eq!(windows[0].used.hundredths(), 2350);
    }

    #[test]
    fn missing_and_malformed_fields_stay_missing() {
        let empty = parse_status_line(br#"{"session_id":"s"}"#).unwrap();
        assert!(empty.is_empty());
        let partial = parse_status_line(
            br#"{"session_id":"s","session_name":7,"rate_limits":{
                "five_hour":{"used_percentage":"12","resets_at":1800003600},
                "seven_day":{"used_percentage":12,"resets_at":null}}}"#,
        )
        .unwrap();
        assert_eq!((&partial.title, partial.five_hours), (&None, None));
        assert_eq!(partial.week.unwrap().resets_at, None);
        let odd = parse_status_line(
            br#"{"session_id":"s","rate_limits":{"seven_day":{"used_percentage":12,"resets_at":"soon"}}}"#,
        )
        .unwrap();
        assert!(
            odd.is_empty(),
            "a limit with an unreadable reset is unknown"
        );
        for bad in [&b"[]"[..], b"{}", br#"{"session_id":""}"#, b"not json"] {
            assert_eq!(parse_status_line(bad), Err(ParseError::InvalidPayload));
        }
    }

    #[test]
    fn a_limit_whose_period_is_over_or_impossible_is_not_current() {
        let limit = |resets_at| {
            Some(StatusLimit {
                used: UsedShare::FULL,
                resets_at,
            })
        };
        let report = StatusReport {
            session: SessionId::new("s").unwrap(),
            configuration: None,
            title: None,
            five_hours: limit(Some(1_799_999_999)),
            week: limit(Some(u64::MAX)),
        };
        assert!(report.windows(read_at()).is_empty());
    }

    #[test]
    fn a_forged_wire_message_is_refused() {
        let message = |status: &str| format!(r#"{{"status":{status}}}"#);
        let valid = message(
            r#"{"session":"s","configuration":null,"title":null,"five_hours":{"used":1,"resets_at":null},"week":null}"#,
        );
        assert!(decode_status(valid.as_bytes()).is_ok());
        for bad in [
            valid.replace("\"used\":1", "\"used\":10001"),
            valid.replace("\"used\":1", "\"used\":-1"),
            valid.replace("\"title\":null", "\"title\":\"\""),
            valid.replace("\"configuration\":null", "\"configuration\":\"abc\""),
            valid.replace("\"week\":null", "\"week\":null,\"prompt\":\"x\""),
            valid.replace("{\"status\"", "{\"kind\":\"Stop\",\"status\""),
            format!("[{valid}]"),
        ] {
            assert_eq!(
                decode_status(bad.as_bytes()),
                Err(ParseError::InvalidPayload),
                "{bad}"
            );
        }
        assert_eq!(
            decode_status(&vec![b' '; MAX_STATUS_BYTES + 1]),
            Err(ParseError::Oversized)
        );
        // Neither decoder accepts the other's message.
        assert!(crate::decode_observation(valid.as_bytes()).is_err());
        assert!(decode_status(br#"{"provider":"Claude","session_id":"s","kind":"Stop"}"#).is_err());
    }

    #[test]
    fn a_previous_command_survives_unchanged() {
        let command = "jq -r '.model' && echo \"ç %PATH% $HOME\" | tee ~/x";
        let argument = encode_previous_command(command).unwrap();
        assert!(argument.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(decode_previous_command(&argument).as_deref(), Some(command));
        assert_eq!(encode_previous_command("  "), None);
        assert_eq!(encode_previous_command(&"x".repeat(4097)), None);
        for bad in ["", "6", "6G", "6A", "ff", "2020"] {
            assert_eq!(decode_previous_command(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_longest_valid_report_fits() {
        let mut report = parse_status_line(br#"{"session_id":"s"}"#).unwrap();
        report.session = SessionId::new(&"\"".repeat(512)).unwrap();
        report.configuration = configuration_from_argument(ID);
        report.title = SessionTitle::new(&"\u{1F984}".repeat(64));
        report.week = Some(StatusLimit {
            used: UsedShare::FULL,
            resets_at: Some(u64::MAX),
        });
        report.five_hours = report.week;
        assert!(report.title.is_some());
        assert!(encode_status(&report).is_ok());
    }
}
