//! The Codex App Server messages Klauvie uses (https://learn.chatgpt.com/docs/app-server.md).
//! [`Call`] is the complete list of what can be asked: every entry only reads, none starts,
//! resumes or changes a conversation. Replies are reduced while parsing: the email address, the
//! message preview and every path stay behind in the discarded text.

use std::time::{Duration, SystemTime};

use klauvie_domain::{SessionId, SessionTitle, UsagePeriod, UsageWindow, UsedShare};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ParseError;

/// The longest reply line that is read. One reply carries at most one thread without its turns.
pub const MAX_REPLY_BYTES: usize = 1024 * 1024;
/// The plan's own limits. Other entries belong to single models and would hide it.
const PLAN_LIMIT: &str = "codex";

/// Everything Klauvie ever sends to an App Server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call<'a> {
    Initialize,
    Initialized,
    /// Who is signed in. Asks for no token refresh.
    ReadAccount,
    ReadLimits,
    /// One conversation's own data, without its turns.
    ReadThread(&'a SessionId),
}

impl Call<'_> {
    /// One JSON line. `id` comes back in the reply; [`Self::Initialized`] has none.
    pub fn line(self, id: u64) -> String {
        let message = match self {
            Self::Initialize => json!({
                "id": id,
                "method": "initialize",
                "params": {
                    "clientInfo": {
                        "name": "klauvie",
                        "title": "Klauvie",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "capabilities": { "experimentalApi": false, "requestAttestation": false },
                },
            }),
            Self::Initialized => json!({ "method": "initialized" }),
            Self::ReadAccount => json!({
                "id": id,
                "method": "account/read",
                "params": { "refreshToken": false },
            }),
            Self::ReadLimits => json!({
                "id": id,
                "method": "account/rateLimits/read",
                "params": { "excludeResetCreditDetails": true },
            }),
            Self::ReadThread(thread) => json!({
                "id": id,
                "method": "thread/read",
                "params": { "threadId": thread.as_str(), "includeTurns": false },
            }),
        };
        format!("{message}\n")
    }
}

/// The parts of a reply Klauvie keeps. An absent field was not in the reply.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    /// Whether the account signs in with ChatGPT and so has plan limits. None: the server named
    /// no account. That also happens while a sign-in is being renewed, so it proves nothing.
    pub plan_account: Option<bool>,
    /// Provider IDs, only ever used to tell accounts apart.
    pub user: Option<String>,
    pub workspace: Option<String>,
    pub limits: Vec<CodexLimit>,
    pub thread: Option<CodexThread>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexThread {
    pub id: SessionId,
    pub title: Option<SessionTitle>,
    /// Codex says the conversation started in an editor panel, not in a terminal or elsewhere.
    pub in_editor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodexLimit {
    pub period: UsagePeriod,
    pub used: UsedShare,
    /// Seconds since the Unix epoch.
    pub resets_at: Option<u64>,
}

impl CodexLimit {
    /// None when the reset time cannot belong to a window that is current at `read_at`.
    pub fn window(self, read_at: SystemTime) -> Option<UsageWindow> {
        let resets_at = match self.resets_at {
            Some(at) => Some(SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(at))?),
            None => None,
        };
        UsageWindow::new(self.period, self.used, resets_at, read_at)
    }
}

/// What one line from the server means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// The reply to the call with this id. `None`: the server refused that call.
    Reply(u64, Option<Reply>),
    /// A notification or a request of the server's own. Klauvie answers none.
    Other,
}

pub fn parse_incoming(line: &[u8]) -> Result<Incoming, ParseError> {
    #[derive(Deserialize)]
    struct Message {
        id: Option<Value>,
        method: Option<serde::de::IgnoredAny>,
        result: Option<Fields>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fields {
        account: Option<Value>,
        user_id: Option<Value>,
        account_id: Option<Value>,
        rate_limits: Option<Value>,
        rate_limits_by_limit_id: Option<Value>,
        thread: Option<Thread>,
    }
    // Typed, so the preview is skipped by the parser and never becomes a value.
    #[derive(Deserialize)]
    struct Thread {
        id: String,
        name: Option<String>,
        source: Option<Value>,
    }

    if line.len() > MAX_REPLY_BYTES {
        return Err(ParseError::Oversized);
    }
    let message: Message = serde_json::from_slice(line).map_err(|_| ParseError::InvalidPayload)?;
    if message.method.is_some() {
        return Ok(Incoming::Other);
    }
    let id = message
        .id
        .as_ref()
        .and_then(Value::as_u64)
        .ok_or(ParseError::InvalidPayload)?;
    let Some(fields) = message.result else {
        return Ok(Incoming::Reply(id, None));
    };
    let text = |value: Option<Value>| {
        value
            .as_ref()
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let by_id = fields
        .rate_limits_by_limit_id
        .as_ref()
        .and_then(|limits| limits.get(PLAN_LIMIT));
    let single = fields.rate_limits.as_ref().filter(|limits| {
        limits
            .get("limitId")
            .and_then(Value::as_str)
            .is_none_or(|id| id == PLAN_LIMIT)
    });
    let limits = by_id.or(single).map_or_else(Vec::new, |snapshot| {
        ["primary", "secondary"]
            .into_iter()
            .filter_map(|name| limit(snapshot.get(name)?))
            .collect()
    });
    let thread = match fields.thread {
        Some(thread) => Some(CodexThread {
            id: SessionId::new(&thread.id).map_err(|_| ParseError::InvalidPayload)?,
            title: thread.name.as_deref().and_then(SessionTitle::new),
            in_editor: thread.source.as_ref().and_then(Value::as_str) == Some("vscode"),
        }),
        None => None,
    };
    Ok(Incoming::Reply(
        id,
        Some(Reply {
            plan_account: fields
                .account
                .as_ref()
                .and_then(|account| account.get("type"))
                .and_then(Value::as_str)
                .map(|kind| kind == "chatgpt"),
            user: text(fields.user_id),
            workspace: text(fields.account_id),
            limits,
            thread,
        }),
    ))
}

/// None when the length of the window or its used share is missing: neither is ever guessed.
fn limit(window: &Value) -> Option<CodexLimit> {
    let resets_at = match window.get("resetsAt") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_u64()?),
    };
    Some(CodexLimit {
        period: UsagePeriod::from_minutes(
            u32::try_from(window.get("windowDurationMins")?.as_u64()?).ok()?,
        )?,
        used: UsedShare::from_percent(window.get("usedPercent")?.as_f64()?)?,
        resets_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(json: &str) -> Reply {
        match parse_incoming(json.as_bytes()).unwrap() {
            Incoming::Reply(_, Some(reply)) => reply,
            other => panic!("not a reply: {other:?}"),
        }
    }

    #[test]
    fn only_reading_calls_exist() {
        let thread = SessionId::new("0199-thread").unwrap();
        let sent: Vec<Value> = [
            Call::Initialize,
            Call::Initialized,
            Call::ReadAccount,
            Call::ReadLimits,
            Call::ReadThread(&thread),
        ]
        .into_iter()
        .map(|call| {
            let line = call.line(7);
            assert_eq!(line.matches('\n').count(), 1);
            serde_json::from_str(&line).unwrap()
        })
        .collect();
        let methods: Vec<_> = sent.iter().map(|m| m["method"].as_str().unwrap()).collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "initialized",
                "account/read",
                "account/rateLimits/read",
                "thread/read"
            ]
        );
        assert_eq!(sent[2]["params"]["refreshToken"], false);
        assert_eq!(sent[4]["params"]["includeTurns"], false);
        assert!(sent[1].get("id").is_none());
    }

    #[test]
    fn plan_limits_are_read_with_their_own_window_length() {
        let reply = reply(
            r#"{"id":3,"result":{"accountId":"w-1","rateLimits":{"limitId":"other","primary":{"usedPercent":99,"windowDurationMins":300}},
            "rateLimitsByLimitId":{"codex_model":{"primary":{"usedPercent":98,"windowDurationMins":300}},
            "codex":{"primary":{"usedPercent":1,"windowDurationMins":300,"resetsAt":1797988645},
            "secondary":{"usedPercent":36,"windowDurationMins":10080,"resetsAt":null},"planType":"plus"}}}}"#,
        );
        assert_eq!(reply.workspace.as_deref(), Some("w-1"));
        assert_eq!(
            reply.limits,
            [
                CodexLimit {
                    period: UsagePeriod::FIVE_HOURS,
                    used: UsedShare::from_hundredths(100).unwrap(),
                    resets_at: Some(1_797_988_645),
                },
                CodexLimit {
                    period: UsagePeriod::WEEK,
                    used: UsedShare::from_hundredths(3_600).unwrap(),
                    resets_at: None,
                },
            ]
        );
    }

    #[test]
    fn a_window_without_its_length_or_share_is_not_guessed() {
        let limits = |windows: &str| {
            reply(&format!(
                r#"{{"id":3,"result":{{"rateLimits":{{"limitId":"codex",{windows}}}}}}}"#
            ))
            .limits
        };
        assert!(limits(r#""primary":{"usedPercent":5,"windowDurationMins":null}"#).is_empty());
        assert!(limits(r#""primary":{"windowDurationMins":300}"#).is_empty());
        assert!(limits(r#""primary":{"usedPercent":-1,"windowDurationMins":300}"#).is_empty());
        assert!(limits(r#""primary":null,"secondary":null"#).is_empty());
        // Limits of a single model are not the plan's limits.
        assert!(
            reply(r#"{"id":3,"result":{"rateLimits":{"limitId":"model","primary":{"usedPercent":5,"windowDurationMins":300}}}}"#)
                .limits
                .is_empty()
        );
    }

    #[test]
    fn the_email_address_and_the_preview_are_left_behind() {
        let account = reply(
            r#"{"id":2,"result":{"account":{"type":"chatgpt","email":"a@b.example","planType":"plus"},"userId":"u-1"}}"#,
        );
        assert_eq!(account.plan_account, Some(true));
        assert_eq!(account.user.as_deref(), Some("u-1"));
        let thread = reply(
            r#"{"id":4,"result":{"thread":{"id":"t-1","preview":"my private prompt","name":"Fix login","cwd":"C:\\secret","turns":[]}}}"#,
        );
        assert_eq!(
            thread.thread,
            Some(CodexThread {
                id: SessionId::new("t-1").unwrap(),
                title: SessionTitle::new("Fix login"),
                in_editor: false,
            })
        );
        let kept = format!("{account:?}{thread:?}");
        for private in ["a@b.example", "private prompt", "secret"] {
            assert!(!kept.contains(private), "{private}");
        }
        // A thread without a name stays without one: the preview never stands in for it.
        let unnamed =
            reply(r#"{"id":4,"result":{"thread":{"id":"t-1","preview":"hello","name":null}}}"#);
        assert_eq!(unnamed.thread.unwrap().title, None);
        let plan = |json| reply(json).plan_account;
        assert_eq!(
            plan(r#"{"id":2,"result":{"account":{"type":"apiKey"}}}"#),
            Some(false)
        );
        assert_eq!(plan(r#"{"id":2,"result":{"account":null}}"#), None);
    }

    #[test]
    fn only_a_conversation_of_an_editor_panel_counts_as_one() {
        let in_editor = |source: &str| {
            reply(&format!(
                r#"{{"id":4,"result":{{"thread":{{"id":"t-1"{source}}}}}}}"#
            ))
            .thread
            .unwrap()
            .in_editor
        };
        assert!(in_editor(r#","source":"vscode""#));
        for other in [
            "",
            r#","source":null"#,
            r#","source":"cli""#,
            r#","source":"unknown""#,
            r#","source":{"custom":"vscode"}"#,
        ] {
            assert!(!in_editor(other), "{other}");
        }
    }

    #[test]
    fn errors_notifications_and_damaged_lines_are_told_apart() {
        let parse = |json: &str| parse_incoming(json.as_bytes());
        assert_eq!(
            parse(r#"{"id":3,"error":{"code":-32600,"message":"x"}}"#),
            Ok(Incoming::Reply(3, None))
        );
        assert_eq!(
            parse(r#"{"method":"account/updated","params":{}}"#),
            Ok(Incoming::Other)
        );
        // A request of the server's own shares the id space and is not a reply.
        assert_eq!(
            parse(r#"{"id":3,"method":"item/commandExecution/requestApproval","params":{}}"#),
            Ok(Incoming::Other)
        );
        assert!(parse("running 1 test").is_err());
        assert!(parse(r#"{"result":{}}"#).is_err());
        assert_eq!(
            parse_incoming(&vec![b' '; MAX_REPLY_BYTES + 1]),
            Err(ParseError::Oversized)
        );
    }
}
