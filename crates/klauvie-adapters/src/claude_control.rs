//! The control messages Klauvie uses to ask the user's own Claude Code program for the plan's
//! usage. They are the ones the Agent SDK sends for `get_usage`, which it marks experimental: a
//! changed answer must therefore end as "no value", never as a guess. [`ControlCall`] is the
//! complete list of what can be sent. None of it is a user message, so no model is asked.

use std::time::{Duration, SystemTime};

use klauvie_domain::{UsagePeriod, UsageWindow, UsedShare};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{MAX_REPLY_BYTES, ParseError};

/// Everything Klauvie ever sends to a Claude Code program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlCall {
    Initialize,
    /// The plan's limits only, without the per-conversation breakdown.
    ReadUsage,
}

impl ControlCall {
    /// One JSON line. `id` comes back in the reply.
    pub fn line(self, id: u64) -> String {
        let request = match self {
            Self::Initialize => json!({ "subtype": "initialize" }),
            Self::ReadUsage => json!({ "subtype": "get_usage", "skip_behaviors": true }),
        };
        let message = json!({
            "type": "control_request",
            "request_id": id.to_string(),
            "request": request,
        });
        format!("{message}\n")
    }
}

/// The parts of a usage answer Klauvie keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeUsage {
    /// Whether this sign-in has plan limits at all. None: the answer did not say.
    pub plan_limits: Option<bool>,
    pub limits: Vec<ClaudeLimit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaudeLimit {
    pub period: UsagePeriod,
    pub used: UsedShare,
    /// None while no window is running.
    pub resets_at: Option<SystemTime>,
}

impl ClaudeLimit {
    /// None when the reset time cannot belong to a window that is current at `read_at`.
    pub fn window(self, read_at: SystemTime) -> Option<UsageWindow> {
        UsageWindow::new(self.period, self.used, self.resets_at, read_at)
    }
}

/// What one line from the program means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlIncoming {
    /// The reply to the call with this id. `None`: the program refused that call.
    Reply(u64, Option<ClaudeUsage>),
    /// Any other message. Klauvie answers none.
    Other,
}

pub fn parse_control(line: &[u8]) -> Result<ControlIncoming, ParseError> {
    // Typed, so everything else, such as the account in the `initialize` reply, is skipped by
    // the parser and never becomes a value.
    #[derive(Deserialize)]
    struct Message {
        r#type: String,
        response: Option<Response>,
    }
    #[derive(Deserialize)]
    struct Response {
        subtype: String,
        request_id: String,
        response: Option<Fields>,
    }
    #[derive(Deserialize)]
    struct Fields {
        rate_limits_available: Option<Value>,
        rate_limits: Option<Limits>,
    }
    #[derive(Deserialize)]
    struct Limits {
        five_hour: Option<Value>,
        seven_day: Option<Value>,
    }

    if line.len() > MAX_REPLY_BYTES {
        return Err(ParseError::Oversized);
    }
    let message: Message = serde_json::from_slice(line).map_err(|_| ParseError::InvalidPayload)?;
    if message.r#type != "control_response" {
        return Ok(ControlIncoming::Other);
    }
    let response = message.response.ok_or(ParseError::InvalidPayload)?;
    let id = response
        .request_id
        .parse()
        .map_err(|_| ParseError::InvalidPayload)?;
    if response.subtype != "success" {
        return Ok(ControlIncoming::Reply(id, None));
    }
    let Some(fields) = response.response else {
        return Ok(ControlIncoming::Reply(id, Some(ClaudeUsage::default())));
    };
    let limits = fields.rate_limits.map_or_else(Vec::new, |limits| {
        [
            (UsagePeriod::FIVE_HOURS, limits.five_hour),
            (UsagePeriod::WEEK, limits.seven_day),
        ]
        .into_iter()
        .filter_map(|(period, window)| limit(period, &window?))
        .collect()
    });
    Ok(ControlIncoming::Reply(
        id,
        Some(ClaudeUsage {
            plan_limits: fields
                .rate_limits_available
                .as_ref()
                .and_then(Value::as_bool),
            limits,
        }),
    ))
}

/// When Claude Code last got the plan's usage from the account. It answers from a copy whenever
/// it cannot or need not ask again, and the answer does not say so; only the copy in its state
/// file has a time. That one number is all that is taken from the file.
pub fn usage_fetched_at(state: &[u8]) -> Option<SystemTime> {
    #[derive(Deserialize)]
    struct State {
        #[serde(rename = "cachedUsageUtilization")]
        usage: Option<Fetched>,
    }
    #[derive(Deserialize)]
    struct Fetched {
        #[serde(rename = "fetchedAtMs")]
        fetched_at: u64,
    }
    let state: State = serde_json::from_slice(state).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(state.usage?.fetched_at))
}

/// None when the used share is missing or the reset time is unreadable: neither is guessed.
fn limit(period: UsagePeriod, window: &Value) -> Option<ClaudeLimit> {
    let rounded = window.get("utilization")?.as_f64()?;
    // The precise value is optional. Whether the limit is reached is the plain value's word.
    let used = match window.get("utilization_precise").and_then(Value::as_f64) {
        Some(precise) if rounded < 100.0 && precise < 100.0 => precise,
        _ => rounded,
    };
    let resets_at = match window.get("resets_at") {
        None | Some(Value::Null) => None,
        Some(value) => Some(instant(value.as_str()?)?),
    };
    Some(ClaudeLimit {
        period,
        used: UsedShare::from_percent(used)?,
        resets_at,
    })
}

/// An ISO 8601 time with an offset, such as `2026-12-25T07:00:00.123456+00:00`, to the second.
fn instant(text: &str) -> Option<SystemTime> {
    fn number(text: &str) -> Option<i64> {
        (!text.is_empty() && text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())?
    }
    /// `count` two-digit fields with `:` between them.
    fn clock<const N: usize>(text: &str) -> Option<[i64; N]> {
        let mut fields = text.split(':');
        let mut values = [0; N];
        for value in &mut values {
            *value = number(fields.next().filter(|field| field.len() == 2)?)?;
        }
        fields.next().is_none().then_some(values)
    }

    let (date, rest) = text.split_once('T')?;
    let mut date = date.split('-');
    let (year, month, day) = (
        number(date.next()?)?,
        number(date.next()?)?,
        number(date.next()?)?,
    );
    if date.next().is_some() || !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=days_in_month).contains(&day) {
        return None;
    }

    let split = rest.find(['Z', '+', '-'])?;
    let (time, zone) = rest.split_at(split);
    let offset = match zone.split_at(1) {
        ("Z", "") => 0,
        (sign @ ("+" | "-"), zone) => {
            let [hours, minutes] = clock(zone)?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            (hours * 3600 + minutes * 60) * if sign == "-" { -1 } else { 1 }
        }
        _ => return None,
    };
    let time = match time.split_once('.') {
        Some((time, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) =>
        {
            time
        }
        Some(_) => return None,
        None => time,
    };
    let [hours, minutes, seconds] = clock(time)?;
    if hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }

    // Days since 1970-01-01, counting years from March so a leap day is a year's last day.
    let shifted = if month > 2 { year } else { year - 1 };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = shifted * 365 + shifted / 4 - shifted / 100 + shifted / 400 + day_of_year - 719_468;
    let total = days * 86_400 + hours * 3600 + minutes * 60 + seconds - offset;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(total).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(fields: &str) -> ClaudeUsage {
        let line = format!(
            r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"2","response":{{{fields}}}}}}}"#
        );
        match parse_control(line.as_bytes()).unwrap() {
            ControlIncoming::Reply(2, Some(usage)) => usage,
            other => panic!("not a reply: {other:?}"),
        }
    }

    fn at(seconds: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
    }

    #[test]
    fn only_two_calls_exist_and_none_is_a_message() {
        for (call, subtype) in [
            (ControlCall::Initialize, "initialize"),
            (ControlCall::ReadUsage, "get_usage"),
        ] {
            let line = call.line(7);
            assert_eq!(line.matches('\n').count(), 1);
            let sent: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(sent["type"], "control_request");
            assert_eq!(sent["request_id"], "7");
            assert_eq!(sent["request"]["subtype"], subtype);
        }
    }

    #[test]
    fn the_two_plan_windows_are_read_and_everything_else_is_left_behind() {
        let usage = usage(
            r#""session":{"total_cost_usd":0},"subscription_type":"pro","account":{"email":"a@b.example"},
            "rate_limits_available":true,"rate_limits":{
            "five_hour":{"utilization":0,"utilization_precise":0,"resets_at":null},
            "seven_day":{"utilization":24,"utilization_precise":23.3,"resets_at":"2026-12-25T07:00:00Z"},
            "seven_day_opus":{"utilization":99,"resets_at":null},"extra_usage":{}}"#,
        );
        assert_eq!(
            usage,
            ClaudeUsage {
                plan_limits: Some(true),
                limits: vec![
                    ClaudeLimit {
                        period: UsagePeriod::FIVE_HOURS,
                        used: UsedShare::from_hundredths(0).unwrap(),
                        resets_at: None,
                    },
                    ClaudeLimit {
                        period: UsagePeriod::WEEK,
                        used: UsedShare::from_hundredths(2_330).unwrap(),
                        resets_at: at(1_798_182_000),
                    },
                ],
            }
        );
    }

    #[test]
    fn a_changed_or_missing_field_is_no_value() {
        let limits = |window: &str| {
            usage(&format!(
                r#""rate_limits_available":true,"rate_limits":{{"five_hour":{window},"seven_day":{{"utilization":5}}}}"#
            ))
            .limits
        };
        for unusable in [
            "null",
            "7",
            "{}",
            r#"{"utilization":null,"utilization_precise":4}"#,
            r#"{"utilization":"5"}"#,
            r#"{"utilization":-1}"#,
            r#"{"utilization":5,"resets_at":"tomorrow"}"#,
            r#"{"utilization":5,"resets_at":1798182000}"#,
        ] {
            let limits = limits(unusable);
            assert_eq!(limits.len(), 1, "{unusable}");
            assert_eq!(limits[0].period, UsagePeriod::WEEK);
        }
        assert_eq!(
            usage(r#""rate_limits_available":false,"rate_limits":null"#),
            ClaudeUsage {
                plan_limits: Some(false),
                limits: Vec::new(),
            }
        );
        assert_eq!(usage(""), ClaudeUsage::default());
    }

    #[test]
    fn a_limit_is_reached_only_when_the_plain_value_says_so() {
        let used = |window: &str| {
            usage(&format!(r#""rate_limits":{{"five_hour":{window}}}"#)).limits[0].used
        };
        assert_eq!(
            used(r#"{"utilization":99,"utilization_precise":100}"#).hundredths(),
            9_900
        );
        assert_eq!(
            used(r#"{"utilization":100,"utilization_precise":99.6}"#),
            UsedShare::FULL
        );
    }

    #[test]
    fn only_the_time_of_the_copy_is_read_from_the_state_file() {
        assert_eq!(
            usage_fetched_at(
                br#"{"oauthAccount":{"emailAddress":"a@b.example"},"projects":{"C:/secret":{}},
                "cachedUsageUtilization":{"fetchedAtMs":1798182000000,"utilization":{}}}"#
            ),
            at(1_798_182_000)
        );
        for unusable in [
            &b""[..],
            b"not json",
            b"{}",
            br#"{"cachedUsageUtilization":null}"#,
            br#"{"cachedUsageUtilization":{}}"#,
            br#"{"cachedUsageUtilization":{"fetchedAtMs":"today"}}"#,
            br#"{"cachedUsageUtilization":{"fetchedAtMs":-1}}"#,
        ] {
            assert_eq!(usage_fetched_at(unusable), None);
        }
    }

    #[test]
    fn refusals_and_other_messages_are_told_apart() {
        assert_eq!(
            parse_control(
                br#"{"type":"control_response","response":{"subtype":"error","request_id":"2","error":"unknown"}}"#
            ),
            Ok(ControlIncoming::Reply(2, None))
        );
        assert_eq!(
            parse_control(br#"{"type":"system","subtype":"init","cwd":"C:\\secret"}"#),
            Ok(ControlIncoming::Other)
        );
        for broken in [
            &b"not json"[..],
            br#"{"type":"control_response"}"#,
            br#"{"type":"control_response","response":{"subtype":"success","request_id":"x"}}"#,
        ] {
            assert_eq!(parse_control(broken), Err(ParseError::InvalidPayload));
        }
        assert_eq!(
            parse_control(&vec![b' '; MAX_REPLY_BYTES + 1]),
            Err(ParseError::Oversized)
        );
    }

    #[test]
    fn reset_times_are_read_with_their_offset() {
        for (text, expected) in [
            ("1970-01-01T00:00:00Z", at(0)),
            ("2000-02-29T12:34:56Z", at(951_827_696)),
            ("2026-12-25T07:00:00Z", at(1_798_182_000)),
            ("2026-12-25T10:00:00+03:00", at(1_798_182_000)),
            ("2026-12-25T01:30:00.123456-05:30", at(1_798_182_000)),
            ("2028-03-01T00:00:00Z", at(1_835_481_600)),
        ] {
            assert_eq!(instant(text), expected, "{text}");
        }
        for broken in [
            "",
            "2026-12-25",
            "2026-12-25T07:00:00",
            "2026-02-29T07:00:00Z",
            "2026-13-01T07:00:00Z",
            "2026-12-00T07:00:00Z",
            "2026-12-25T24:00:00Z",
            "2026-12-25T07:00Z",
            "2026-12-25T07:00:00.Z",
            "2026-12-25T07:00:00Zx",
            "2026-12-25T07:00:00+3",
            "1970-01-01T00:00:00+01:00",
            "20261-12-25T07:00:00Z",
            "2026-12-25T+7:00:00Z",
        ] {
            assert_eq!(instant(broken), None, "{broken}");
        }
    }
}
