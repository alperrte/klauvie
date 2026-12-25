use std::{collections::HashSet, time::Instant};

use klauvie_core::NotificationPriority;
use klauvie_domain::{AgentState, Provider, SessionId, SessionKey, SessionLifecycle};
use rusqlite::params;

use super::overview::{
    NOTIFICATION_COUNTS_SQL, SESSION_NOTIFICATION_TOTALS_SQL, desk_sql, section_sql,
    session_counts_sql, session_notifications_sql,
};
use super::*;

const CLAUDE: i64 = 1;
const CODEX: i64 = 2;
const UNKNOWN: i64 = 0;
const ACTIVITY: i64 = 1;
const ATTENTION: i64 = 2;
const REVIEW: i64 = 3;

use DashboardSection::{Activity, LastKnown, Other, Review, Waiting};

struct Fixture {
    _temp: tempfile::TempDir,
    storage: Storage,
}

fn open() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open(temp.path().join("private")).unwrap();
    Fixture {
        _temp: temp,
        storage,
    }
}

fn add(storage: &Storage, provider: i64, id: &str, state: i64, seen: i64, changed: i64) -> i64 {
    add_with(storage, provider, id, state, 0, seen, changed)
}

fn add_with(
    storage: &Storage,
    provider: i64,
    id: &str,
    state: i64,
    lifecycle: i64,
    seen: i64,
    changed: i64,
) -> i64 {
    storage
        .connection
        .execute(
            "INSERT INTO sessions(provider, provider_session_id, state, attention, lifecycle,
                 last_seen_utc, state_changed_utc)
             VALUES (?1, ?2, ?3, CASE WHEN ?3 = 2 THEN 1 END, ?4, ?5, ?6)",
            params![provider, id, state, lifecycle, seen, changed],
        )
        .unwrap();
    storage.connection.last_insert_rowid()
}

/// `count` sessions named `{prefix}{n}` for n in 1..=count, alternating Codex (odd n) and
/// Claude (even n); NeedsAttention gets the attention kind it requires.
fn bulk(storage: &Storage, prefix: &str, count: i64, state: i64, seen: i64) {
    bulk_for(storage, prefix, count, state, seen, None);
}

fn bulk_for(
    storage: &Storage,
    prefix: &str,
    count: i64,
    state: i64,
    seen: i64,
    provider: Option<i64>,
) {
    storage
        .connection
        .execute(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?2)
             INSERT INTO sessions(provider, provider_session_id, state, attention, lifecycle,
                 last_seen_utc, state_changed_utc)
             SELECT coalesce(?5, 1 + i % 2), ?1 || i, ?3, CASE WHEN ?3 = 2 THEN 1 END, 0,
                 ?4 + i, ?4 + i
             FROM n WHERE ?2 > 0",
            params![prefix, count, state, seen, provider],
        )
        .unwrap();
}

/// The keys `bulk` stores.
fn bulk_keys(prefix: &str, count: i64) -> Vec<SessionKey> {
    (1..=count)
        .map(|n| {
            let provider = if n % 2 == 0 {
                Provider::Claude
            } else {
                Provider::Codex
            };
            key(provider, &format!("{prefix}{n}"))
        })
        .collect()
}

/// Kind 0 is ReadyToReview (P2); 1..=3 are attention kinds (P1). Returns the receipt.
fn notify(
    storage: &Storage,
    provider: i64,
    id: &str,
    kind: i64,
    read: bool,
    dismissed: bool,
) -> i64 {
    storage
        .connection
        .execute(
            "INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc)
             VALUES (?1, ?2, 1, 1, 10)",
            params![provider, id],
        )
        .unwrap();
    let receipt = storage.connection.last_insert_rowid();
    storage
        .connection
        .execute(
            "INSERT INTO notifications VALUES (?1, ?2, ?3, ?4, ?5, 10, ?6, ?7)",
            params![
                receipt,
                provider,
                id,
                if kind == 0 { 2 } else { 1 },
                kind,
                read.then_some(11),
                dismissed.then_some(12)
            ],
        )
        .unwrap();
    receipt
}

fn key(provider: Provider, id: &str) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(id).unwrap(),
    }
}

fn windows(size: u32) -> Sections<u32> {
    Sections {
        waiting: size,
        review: size,
        activity: size,
        last_known: size,
        other: size,
    }
}

fn read_with(
    storage: &Storage,
    live: &[SessionKey],
    provider: Option<Provider>,
    windows: Sections<u32>,
) -> DashboardOverview {
    let overview = storage
        .dashboard_overview(&OverviewRequest {
            live,
            provider,
            windows,
        })
        .unwrap();
    assert_consistent(&overview, provider);
    overview
}

fn read(storage: &Storage, live: &[SessionKey], window: u32) -> DashboardOverview {
    read_with(storage, live, None, windows(window))
}

/// Every listed session belongs to its section by the Rust rule, appears once, matches the
/// provider filter, and the section totals add up to the filtered session counts.
fn assert_consistent(overview: &DashboardOverview, provider: Option<Provider>) {
    let mut seen = HashSet::new();
    for section in DashboardSection::ALL {
        let listed = overview.sections.get(section);
        assert!(listed.sessions.len() as u64 <= listed.total, "{section:?}");
        for entry in &listed.sessions {
            let session = &entry.record.session;
            assert_eq!(
                DashboardSection::of(session.state, session.lifecycle, entry.live),
                section
            );
            assert!(provider.is_none_or(|only| only == session.key.provider));
            assert!(seen.insert(entry.record.id), "listed twice");
        }
    }
    let totals: u64 = DashboardSection::ALL
        .iter()
        .map(|section| overview.sections.get(*section).total)
        .sum();
    let counted: u64 = overview
        .sessions
        .iter()
        .filter(|count| provider.is_none_or(|only| only == count.provider))
        .map(|count| count.count)
        .sum();
    assert_eq!(totals, counted);
}

fn ids(sessions: &OverviewSection) -> Vec<&str> {
    sessions
        .sessions
        .iter()
        .map(|entry| entry.record.session.key.session_id.as_str())
        .collect()
}

fn totals(overview: &DashboardOverview) -> [u64; 5] {
    DashboardSection::ALL.map(|section| overview.sections.get(section).total)
}

#[test]
fn empty_database_has_no_rows_and_zero_totals() {
    let fixture = open();
    let overview = read(&fixture.storage, &[], 50);
    for section in DashboardSection::ALL {
        assert_eq!(overview.sections.get(section), &OverviewSection::default());
    }
    assert!(overview.sessions.is_empty());
    assert!(overview.notification_counts.is_empty());
    assert_eq!(overview.desk, DeskNotifications::default());
}

#[test]
fn section_windows_and_totals_at_boundaries() {
    for count in [1, 49, 50, 51, 200, 201] {
        let fixture = open();
        let storage = &fixture.storage;
        bulk(storage, "wait-", count, ATTENTION, 1_000);
        bulk(storage, "rev-", count, REVIEW, 1_000);
        bulk(storage, "act-", count, ACTIVITY, 1_000);
        bulk(storage, "lk-", count, ATTENTION, 1_000);
        bulk(storage, "unk-", count, UNKNOWN, 1_000);
        let live: Vec<_> = ["wait-", "rev-", "act-"]
            .into_iter()
            .flat_map(|prefix| bulk_keys(prefix, count))
            .collect();
        let total = u64::try_from(count).unwrap();
        for window in [50, 200] {
            let overview = read(storage, &live, window);
            for section in DashboardSection::ALL {
                let listed = overview.sections.get(section);
                assert_eq!(
                    listed.sessions.len(),
                    count.min(i64::from(window)) as usize,
                    "{section:?} {count} {window}"
                );
                assert_eq!(listed.total, total, "{section:?}");
            }
        }
    }
}

#[test]
fn many_waiting_sessions_do_not_hide_the_other_sections() {
    let fixture = open();
    let storage = &fixture.storage;
    bulk(storage, "p1-", 450, ATTENTION, 1_000);
    bulk(storage, "rr-", 3, REVIEW, 5_000);
    bulk(storage, "lk-p1-", 2, ATTENTION, 1);
    // Equal state-change times across the window boundary still order by row ID.
    storage
        .connection
        .execute(
            "UPDATE sessions SET state_changed_utc = 1150, last_seen_utc = 1150
             WHERE id BETWEEN 190 AND 215",
            [],
        )
        .unwrap();
    let mut live = bulk_keys("p1-", 450);
    live.extend(bulk_keys("rr-", 3));
    let first = read(storage, &live, 200);
    assert_eq!(first.sections.waiting.sessions.len(), 200);
    assert_eq!(totals(&first), [450, 3, 0, 2, 0]);
    assert_eq!(ids(&first.sections.review), ["rr-3", "rr-2", "rr-1"]);
    assert_eq!(ids(&first.sections.last_known), ["lk-p1-2", "lk-p1-1"]);

    // A larger window reaches every waiting session; the first 200 are a prefix of it.
    let all = read(storage, &live, 450);
    let waiting = &all.sections.waiting.sessions;
    assert_eq!(waiting.len(), 450);
    assert_eq!(waiting[..200], first.sections.waiting.sessions[..]);
    let micros = |at| crate::values::to_utc(at).unwrap();
    let order: Vec<_> = waiting
        .iter()
        .map(|entry| {
            let session = &entry.record.session;
            (micros(session.state_changed_at.unwrap()), entry.record.id)
        })
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn growing_windows_reach_every_waiting_session_while_data_changes() {
    let fixture = open();
    let storage = &fixture.storage;
    bulk(storage, "p1-", 450, ATTENTION, 1_000);
    let mut live = bulk_keys("p1-", 450);
    let mut window = 200;
    let mut reads = 0;
    loop {
        let overview = read(storage, &live, window);
        reads += 1;
        let waiting = &overview.sections.waiting;
        // Every read is complete for its own data: the window, or every waiting session.
        assert_eq!(
            waiting.sessions.len() as u64,
            waiting.total.min(u64::from(window))
        );
        if waiting.sessions.len() as u64 == waiting.total {
            let stored: i64 = storage
                .connection
                .query_row(
                    "SELECT count(*) FROM sessions WHERE state = 2 AND lifecycle = 0",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(waiting.total, stored as u64);
            break;
        }
        // A commit between reads: one more waiting session, one waiting session reviewed.
        let id = format!("new-{reads}");
        add(storage, CLAUDE, &id, ATTENTION, 9_000, 9_000);
        live.push(key(Provider::Claude, &id));
        storage
            .connection
            .execute(
                "UPDATE sessions SET state = 3, attention = NULL
                 WHERE id = (SELECT min(id) FROM sessions WHERE state = 2)",
                [],
            )
            .unwrap();
        window += 200;
        assert!(reads < 5, "the window must outgrow the changes");
    }
    assert_eq!(reads, 3);
}

#[test]
fn old_attention_session_is_not_hidden_by_newer_activity() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "old-live-p1", ATTENTION, 1, 1);
    add(storage, CLAUDE, "old-lk-p1", ATTENTION, 2, 2);
    bulk(storage, "new-", 300, ACTIVITY, 10_000);
    bulk(storage, "lk-new-", 300, ACTIVITY, 20_000);
    let mut live = bulk_keys("new-", 300);
    live.push(key(Provider::Claude, "old-live-p1"));
    let overview = read(storage, &live, 50);
    assert_eq!(ids(&overview.sections.waiting), ["old-live-p1"]);
    assert_eq!(ids(&overview.sections.last_known)[0], "old-lk-p1");
    assert_eq!(ids(&overview.sections.last_known)[1], "lk-new-300");
    assert_eq!(ids(&overview.sections.activity)[0], "new-300");
    assert_eq!(totals(&overview), [1, 0, 300, 301, 0]);
}

#[test]
fn sections_follow_the_design_rules_and_orders() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "live-na-late", ATTENTION, 90, 50);
    add(storage, CLAUDE, "live-na-early", ATTENTION, 95, 30);
    add(storage, CLAUDE, "live-rr-old", REVIEW, 99, 40);
    add(storage, CODEX, "live-rr-new", REVIEW, 98, 60);
    add(storage, CODEX, "live-act", ACTIVITY, 150, 150);
    add(storage, CLAUDE, "lk-na-old", ATTENTION, 20, 20);
    add(storage, CODEX, "lk-na-new", ATTENTION, 70, 10);
    add(storage, CLAUDE, "lk-rr", REVIEW, 100, 100);
    add(storage, CLAUDE, "lk-act", ACTIVITY, 300, 300);
    add_with(storage, CLAUDE, "ended-na", ATTENTION, 1, 200, 200);
    add_with(storage, CODEX, "live-ended", REVIEW, 1, 210, 210);
    add(storage, CLAUDE, "unknown", UNKNOWN, 160, 160);
    add(storage, CODEX, "live-unknown", UNKNOWN, 170, 170);
    let live = [
        key(Provider::Claude, "live-na-late"),
        key(Provider::Claude, "live-na-early"),
        key(Provider::Claude, "live-rr-old"),
        key(Provider::Codex, "live-rr-new"),
        key(Provider::Codex, "live-act"),
        key(Provider::Codex, "live-ended"),
        key(Provider::Codex, "live-unknown"),
        // Keys without a stored session and repeated keys change nothing.
        key(Provider::Codex, "not-stored"),
        key(Provider::Claude, "live-na-late"),
    ];
    let overview = read(storage, &live, 50);
    let sections = &overview.sections;
    assert_eq!(ids(&sections.waiting), ["live-na-early", "live-na-late"]);
    assert_eq!(ids(&sections.review), ["live-rr-new", "live-rr-old"]);
    assert_eq!(ids(&sections.activity), ["live-act"]);
    assert_eq!(
        ids(&sections.last_known),
        ["lk-na-new", "lk-na-old", "lk-act", "lk-rr"]
    );
    assert_eq!(
        ids(&sections.other),
        ["live-ended", "ended-na", "live-unknown", "unknown"]
    );
    assert_eq!(totals(&overview), [2, 2, 1, 4, 4]);
}

#[test]
fn section_rule_matches_the_design_order() {
    let attention = AgentState::NeedsAttention(klauvie_domain::AttentionKind::Permission);
    let observed = SessionLifecycle::Observed;
    let ended = SessionLifecycle::Ended;
    for (state, lifecycle, live, section) in [
        (attention, observed, true, Waiting),
        (AgentState::ReadyToReview, observed, true, Review),
        (AgentState::ActivityObserved, observed, true, Activity),
        (attention, observed, false, LastKnown),
        (AgentState::ReadyToReview, observed, false, LastKnown),
        (AgentState::ActivityObserved, observed, false, LastKnown),
        (AgentState::Unknown, observed, true, Other),
        (AgentState::Unknown, observed, false, Other),
        (attention, ended, true, Other),
        (AgentState::ReadyToReview, ended, false, Other),
    ] {
        assert_eq!(DashboardSection::of(state, lifecycle, live), section);
    }
}

#[test]
fn equal_sort_keys_use_the_row_id() {
    let fixture = open();
    let storage = &fixture.storage;
    for prefix in ["na", "rr", "act", "lk"] {
        for suffix in ["a", "b", "c"] {
            let state = match prefix {
                "na" | "lk" => ATTENTION,
                "rr" => REVIEW,
                _ => ACTIVITY,
            };
            add(
                storage,
                CLAUDE,
                &format!("{prefix}-{suffix}"),
                state,
                50,
                10,
            );
        }
    }
    let live: Vec<_> = ["na", "rr", "act"]
        .into_iter()
        .flat_map(|prefix| ["a", "b", "c"].map(|suffix| format!("{prefix}-{suffix}")))
        .map(|id| key(Provider::Claude, &id))
        .collect();
    let overview = read(storage, &live, 50);
    assert_eq!(ids(&overview.sections.waiting), ["na-a", "na-b", "na-c"]);
    assert_eq!(ids(&overview.sections.review), ["rr-c", "rr-b", "rr-a"]);
    assert_eq!(
        ids(&overview.sections.activity),
        ["act-c", "act-b", "act-a"]
    );
    assert_eq!(ids(&overview.sections.last_known), ["lk-c", "lk-b", "lk-a"]);
    for _ in 0..3 {
        assert_eq!(read(storage, &live, 50), overview);
    }
}

#[test]
fn provider_filter_reaches_sessions_missing_from_the_unfiltered_window() {
    let fixture = open();
    let storage = &fixture.storage;
    // 450 Claude sessions, all newer than the 50 Codex sessions, in every section.
    for (prefix, state) in [("na-", ATTENTION), ("rr-", REVIEW), ("act-", ACTIVITY)] {
        bulk_for(
            storage,
            &format!("cc-{prefix}"),
            150,
            state,
            10_000,
            Some(CLAUDE),
        );
        bulk_for(storage, &format!("cx-{prefix}"), 10, state, 1, Some(CODEX));
    }
    bulk_for(storage, "cx-lk-", 10, ACTIVITY, 1, Some(CODEX));
    bulk_for(storage, "cx-unk-", 10, UNKNOWN, 1, Some(CODEX));
    let live: Vec<_> = ["na-", "rr-", "act-"]
        .into_iter()
        .flat_map(|prefix| {
            (1..=150)
                .map(move |n| key(Provider::Claude, &format!("cc-{prefix}{n}")))
                .chain((1..=10).map(move |n| key(Provider::Codex, &format!("cx-{prefix}{n}"))))
        })
        .collect();
    // Waiting sorts oldest first, so make the Codex ones the newest there too.
    storage
        .connection
        .execute(
            "UPDATE sessions SET state_changed_utc = 50000, last_seen_utc = 50000 WHERE provider_session_id LIKE 'cx-na-%'",
            [],
        )
        .unwrap();

    let all = read(storage, &live, 50);
    assert_eq!(totals(&all), [160, 160, 160, 10, 10]);
    for section in [Waiting, Review, Activity] {
        assert!(
            ids(all.sections.get(section))
                .iter()
                .all(|id| id.starts_with("cc-")),
            "{section:?}"
        );
    }

    let codex = read_with(storage, &live, Some(Provider::Codex), windows(50));
    assert_eq!(totals(&codex), [10, 10, 10, 10, 10]);
    for section in DashboardSection::ALL {
        let listed = codex.sections.get(section);
        assert_eq!(listed.sessions.len(), 10, "{section:?}");
        assert!(ids(listed).iter().all(|id| id.starts_with("cx-")));
    }
    // The desk follows the same filter.
    notify(storage, CLAUDE, "cc-na-1", 1, false, false);
    notify(storage, CODEX, "cx-na-1", 1, false, false);
    let codex = read_with(storage, &live, Some(Provider::Codex), windows(50));
    assert_eq!(codex.desk.records.len(), 1);
    assert_eq!(codex.desk.records[0].session.provider, Provider::Codex);

    let claude = read_with(storage, &live, Some(Provider::Claude), windows(50));
    assert_eq!(totals(&claude), [150, 150, 150, 0, 0]);
    // Counts always cover every provider, so the provider selector can show both totals.
    for overview in [&all, &codex, &claude] {
        let total: u64 = overview.sessions.iter().map(|count| count.count).sum();
        assert_eq!(total, 500);
    }
}

#[test]
fn session_counts_split_live_last_known_state_and_lifecycle() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "a", ATTENTION, 10, 10);
    add(storage, CLAUDE, "b", ATTENTION, 11, 11);
    add(storage, CLAUDE, "c", REVIEW, 12, 12);
    add_with(storage, CODEX, "d", REVIEW, 1, 13, 13);
    add(storage, CODEX, "e", ACTIVITY, 14, 14);
    let live = [key(Provider::Claude, "a"), key(Provider::Codex, "e")];
    let overview = read(storage, &live, 50);
    let count = |provider, state: fn(&AgentState) -> bool, lifecycle, live| {
        overview
            .sessions
            .iter()
            .filter(|c| {
                c.provider == provider
                    && state(&c.state)
                    && c.lifecycle == lifecycle
                    && c.live == live
            })
            .map(|c| c.count)
            .sum::<u64>()
    };
    let attention = |state: &AgentState| matches!(state, AgentState::NeedsAttention(_));
    let review = |state: &AgentState| *state == AgentState::ReadyToReview;
    let activity = |state: &AgentState| *state == AgentState::ActivityObserved;
    let observed = SessionLifecycle::Observed;
    assert_eq!(count(Provider::Claude, attention, observed, true), 1);
    assert_eq!(count(Provider::Claude, attention, observed, false), 1);
    assert_eq!(count(Provider::Claude, review, observed, false), 1);
    assert_eq!(
        count(Provider::Codex, review, SessionLifecycle::Ended, false),
        1
    );
    assert_eq!(count(Provider::Codex, activity, observed, true), 1);
    assert_eq!(overview.sessions.iter().map(|c| c.count).sum::<u64>(), 5);
    // The ended ReadyToReview session is in Other, not in a priority section.
    assert_eq!(totals(&overview), [1, 0, 1, 2, 1]);
}

#[test]
fn notification_counts_and_per_session_mapping() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "busy", ATTENTION, 10, 10);
    add(storage, CODEX, "quiet", REVIEW, 11, 11);
    add(storage, CODEX, "none", ACTIVITY, 12, 12);
    // Same session id under the other provider is a different session.
    add(storage, CODEX, "busy", ACTIVITY, 13, 13);
    notify(storage, CLAUDE, "busy", 1, false, false);
    notify(storage, CLAUDE, "busy", 2, true, false);
    notify(storage, CLAUDE, "busy", 0, false, true);
    notify(storage, CLAUDE, "busy", 0, true, true);
    notify(storage, CODEX, "quiet", 0, false, false);
    let overview = read(storage, &[], 50);
    let entries: Vec<_> = DashboardSection::ALL
        .iter()
        .flat_map(|section| &overview.sections.get(*section).sessions)
        .map(|entry| {
            let key = &entry.record.session.key;
            (
                key.provider,
                key.session_id.as_str(),
                entry.unread,
                entry.active,
            )
        })
        .collect();
    assert!(entries.contains(&(Provider::Claude, "busy", 1, 2)));
    assert!(entries.contains(&(Provider::Codex, "quiet", 1, 1)));
    assert!(entries.contains(&(Provider::Codex, "none", 0, 0)));
    assert!(entries.contains(&(Provider::Codex, "busy", 0, 0)));
    assert_eq!(entries.len(), 4);
    let find = |read, dismissed, priority| {
        overview
            .notification_counts
            .iter()
            .filter(|c: &&NotificationCount| {
                c.read == read && c.dismissed == dismissed && c.priority == priority
            })
            .map(|c| c.count)
            .sum::<u64>()
    };
    use NotificationPriority::{P1, P2};
    assert_eq!(find(false, false, P1), 1);
    assert_eq!(find(true, false, P1), 1);
    assert_eq!(find(false, true, P2), 1);
    assert_eq!(find(true, true, P2), 1);
    assert_eq!(find(false, false, P2), 1);
    let total: u64 = overview.notification_counts.iter().map(|c| c.count).sum();
    assert_eq!(total, 5);
}

#[test]
fn each_overview_describes_only_the_data_it_read() {
    let fixture = open();
    let storage = &fixture.storage;
    bulk(storage, "p1-", 201, ATTENTION, 100);
    let first = read(storage, &[], 200);
    assert_eq!(first.sections.last_known.total, 201);
    add(storage, CLAUDE, "arrived", ATTENTION, 10_000, 10_000);
    notify(storage, CLAUDE, "arrived", 1, false, false);
    // The old overview is unchanged; the next one is a full replacement with the new row.
    assert_eq!(first.sections.last_known.total, 201);
    let second = read(storage, &[], 200);
    assert_eq!(second.sections.last_known.total, 202);
    assert_eq!(ids(&second.sections.last_known)[0], "arrived");
    assert_eq!(second.sections.last_known.sessions[0].unread, 1);
    assert_eq!(second.desk.records.len(), 1);
}

/// (session, receipt) of every note the overview offers to the desk, in its order.
fn desk(overview: &DashboardOverview) -> Vec<(&str, i64)> {
    let records = overview.desk.records.iter();
    records
        .map(|notice| (notice.session.session_id.as_str(), notice.receipt_order))
        .collect()
}

#[test]
fn old_read_requests_never_keep_a_new_review_off_the_desk() {
    let fixture = open();
    let storage = &fixture.storage;
    // Read and never dismissed: how a few weeks of answered questions look in a real database.
    bulk_for(storage, "answered-", 60, ACTIVITY, 10, Some(CLAUDE));
    bulk_for(storage, "earlier-", 60, ATTENTION, 10, Some(CLAUDE));
    for n in 1..=60 {
        notify(storage, CLAUDE, &format!("answered-{n}"), 2, true, false);
        notify(storage, CLAUDE, &format!("earlier-{n}"), 2, true, false);
    }
    add(storage, CLAUDE, "finished", REVIEW, 100, 100);
    let live = [key(Provider::Claude, "finished")];
    assert_eq!(desk(&read(storage, &live, 50)), []);

    let receipt = notify(storage, CLAUDE, "finished", 0, false, false);
    let overview = read(storage, &live, 50);
    assert_eq!(desk(&overview), [("finished", receipt)]);
    assert!(!overview.desk.more);
}

#[test]
fn one_noisy_session_never_fills_the_desk() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "noisy", ATTENTION, 10, 10);
    add(storage, CLAUDE, "calm", REVIEW, 10, 10);
    let calm = notify(storage, CLAUDE, "calm", 0, false, false);
    let mut newest = 0;
    for _ in 0..120 {
        newest = notify(storage, CLAUDE, "noisy", 1, false, false);
    }
    let live = [
        key(Provider::Claude, "noisy"),
        key(Provider::Claude, "calm"),
    ];
    let overview = read(storage, &live, 50);
    assert_eq!(desk(&overview), [("noisy", newest), ("calm", calm)]);
    assert!(!overview.desk.more);
}

/// A new turn of a live session outdates its unread review. A session of an earlier run keeps it:
/// nothing was seen since.
#[test]
fn a_review_leaves_the_desk_when_its_live_session_works_again() {
    let fixture = open();
    let storage = &fixture.storage;
    for (id, state) in [
        ("again", ACTIVITY),
        ("unknown", UNKNOWN),
        ("finished", REVIEW),
    ] {
        add(storage, CLAUDE, id, state, 10, 10);
        notify(storage, CLAUDE, id, 0, false, false);
    }
    add(storage, CLAUDE, "earlier", ACTIVITY, 10, 10);
    notify(storage, CLAUDE, "earlier", 0, false, false);
    let live = ["again", "unknown", "finished"].map(|id| key(Provider::Claude, id));
    let overview = read(storage, &live, 50);
    let noted: Vec<_> = desk(&overview).into_iter().map(|(id, _)| id).collect();
    assert_eq!(noted, ["finished", "earlier"]);
}

#[test]
fn the_desk_keeps_open_requests_and_drops_resolved_and_dismissed_ones() {
    let fixture = open();
    let storage = &fixture.storage;
    for (id, state) in [
        ("waiting-read", ATTENTION),
        ("waiting-unread", ATTENTION),
        ("dismissed", ATTENTION),
        ("moved-on", ACTIVITY),
        ("review-read", REVIEW),
        ("review", REVIEW),
        ("earlier-read", ATTENTION),
        ("earlier", ATTENTION),
    ] {
        add(storage, CLAUDE, id, state, 10, 10);
    }
    let note = |id, kind, read, dismissed| notify(storage, CLAUDE, id, kind, read, dismissed);
    let earlier = note("earlier", 1, false, false);
    note("earlier-read", 1, true, false);
    let waiting_read = note("waiting-read", 1, true, false);
    // Only the newest review of a session is offered.
    let review_old = note("review", 0, false, false);
    let review = note("review", 0, false, false);
    let waiting_unread = note("waiting-unread", 2, false, false);
    note("dismissed", 1, false, true);
    note("moved-on", 1, false, false);
    note("moved-on", 1, true, false);
    note("review-read", 0, true, false);
    assert!(review_old < review);

    let live: Vec<_> = [
        "waiting-read",
        "waiting-unread",
        "dismissed",
        "moved-on",
        "review-read",
        "review",
    ]
    .map(|id| key(Provider::Claude, id))
    .into();
    let overview = read(storage, &live, 50);
    assert_eq!(
        desk(&overview),
        [
            ("waiting-unread", waiting_unread),
            ("waiting-read", waiting_read),
            ("review", review),
            ("earlier", earlier),
        ]
    );
}

#[test]
fn session_notifications_reach_sessions_past_the_global_list() {
    let fixture = open();
    let storage = &fixture.storage;
    add(storage, CLAUDE, "target", REVIEW, 10, 10);
    add(storage, CODEX, "target", REVIEW, 10, 10);
    let mut target = Vec::new();
    for n in 0..30 {
        target.push(notify(
            storage,
            CLAUDE,
            "target",
            n % 2,
            n % 5 == 0,
            n % 3 == 0,
        ));
    }
    // Sixty newer notifications of other sessions fill the desk's window first.
    bulk_for(storage, "noisy-", 60, ATTENTION, 20, Some(CLAUDE));
    for n in 1..=60 {
        notify(storage, CLAUDE, &format!("noisy-{n}"), 1, false, false);
    }
    // The same session ID under the other provider is a different session.
    notify(storage, CODEX, "target", 1, false, false);
    let session = key(Provider::Claude, "target");
    let global = read(storage, &[], 50);
    assert_eq!(global.desk.records.len(), 50);
    assert!(global.desk.more);
    assert!(
        global
            .desk
            .records
            .iter()
            .all(|notice| notice.session != session)
    );

    let drawer = storage.session_notifications(&session, 50, 50).unwrap();
    assert_eq!(drawer.session.unwrap().session.key, session);
    assert_eq!((drawer.active_total, drawer.dismissed_total), (20, 10));
    // Active and read: 5, 10, 20 and 25.
    assert_eq!(drawer.unread_total, 16);
    assert_eq!((drawer.active.len(), drawer.dismissed.len()), (20, 10));
    let receipts: HashSet<_> = drawer
        .active
        .iter()
        .chain(&drawer.dismissed)
        .map(|notice| notice.receipt_order)
        .collect();
    assert_eq!(receipts, target.iter().copied().collect());
    assert!(
        drawer
            .active
            .iter()
            .all(|notice| notice.dismissed_at.is_none())
    );
    assert!(
        drawer
            .dismissed
            .iter()
            .all(|notice| notice.dismissed_at.is_some())
    );
    // Active: P1 first, then the newest first. Dismissed: the newest first.
    let active: Vec<_> = drawer
        .active
        .iter()
        .map(|notice| {
            (
                notice.priority != NotificationPriority::P1,
                -notice.receipt_order,
            )
        })
        .collect();
    assert!(active.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(
        drawer
            .dismissed
            .windows(2)
            .all(|pair| pair[0].receipt_order > pair[1].receipt_order)
    );

    // Small windows keep the order and the totals.
    let small = storage.session_notifications(&session, 3, 2).unwrap();
    assert_eq!(small.active[..], drawer.active[..3]);
    assert_eq!(small.dismissed[..], drawer.dismissed[..2]);
    assert_eq!((small.active_total, small.dismissed_total), (20, 10));

    let unknown = storage
        .session_notifications(&key(Provider::Claude, "gone"), 50, 50)
        .unwrap();
    assert_eq!(unknown.session, None);
    assert!(unknown.active.is_empty() && unknown.dismissed.is_empty());
    assert_eq!((unknown.active_total, unknown.dismissed_total), (0, 0));
    assert_eq!(unknown.unread_total, 0);
}

#[test]
fn invalid_requests_are_rejected() {
    let fixture = open();
    let storage = &fixture.storage;
    let request = |live, windows| OverviewRequest {
        live,
        provider: None,
        windows,
    };
    for section in DashboardSection::ALL {
        for window in [0, MAX_OVERVIEW_WINDOW + 1] {
            let mut sizes = windows(50);
            *sizes.get_mut(section) = window;
            assert!(matches!(
                storage.dashboard_overview(&request(&[], sizes)),
                Err(StorageError::InvalidInput("overview window"))
            ));
        }
    }
    assert!(
        storage
            .dashboard_overview(&request(&[], windows(MAX_OVERVIEW_WINDOW)))
            .is_ok()
    );
    let many: Vec<_> = (0..=MAX_LIVE_SESSIONS)
        .map(|n| key(Provider::Claude, &format!("s{n}")))
        .collect();
    assert!(matches!(
        storage.dashboard_overview(&request(&many, windows(50))),
        Err(StorageError::InvalidInput("live session count"))
    ));
    assert!(
        storage
            .dashboard_overview(&request(&many[..MAX_LIVE_SESSIONS], windows(50)))
            .is_ok()
    );
    let session = key(Provider::Claude, "s");
    for (active, dismissed) in [
        (0, 1),
        (1, 0),
        (MAX_SESSION_NOTIFICATIONS + 1, 1),
        (1, MAX_SESSION_NOTIFICATIONS + 1),
    ] {
        assert!(matches!(
            storage.session_notifications(&session, active, dismissed),
            Err(StorageError::InvalidInput("session notification window"))
        ));
    }
}

fn plan(storage: &Storage, sql: &str) -> String {
    let mut statement = storage
        .connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .unwrap();
    let unbound = vec![rusqlite::types::Value::Null; statement.parameter_count()];
    let rows = statement
        .query_map(rusqlite::params_from_iter(unbound), |row| {
            row.get::<_, String>(3)
        })
        .unwrap();
    rows.map(|row| row.unwrap()).collect::<Vec<_>>().join("\n")
}

#[test]
fn query_plans_use_the_existing_indexes() {
    let fixture = open();
    let storage = &fixture.storage;
    for section in DashboardSection::ALL {
        for provider in [false, true] {
            let plan = plan(storage, &section_sql(section, provider));
            println!("-- {section:?} provider={provider}\n{plan}");
            // Per-session notification counts use the session index, never a scan.
            assert!(plan.contains("notifications_by_session"), "{plan}");
            assert!(!plan.contains("SCAN n"), "{plan}");
        }
    }
    let counts = plan(storage, &session_counts_sql());
    let notices = plan(storage, NOTIFICATION_COUNTS_SQL);
    for provider in [false, true] {
        let desk = plan(storage, &desk_sql(provider));
        println!("-- desk provider={provider}\n{desk}");
        // Only active notifications are read, and their sessions by key.
        assert!(!desk.contains("SCAN s"), "{desk}");
        assert!(desk.contains("notifications_"), "{desk}");
    }
    let totals = plan(storage, SESSION_NOTIFICATION_TOTALS_SQL);
    let active = plan(storage, &session_notifications_sql(false));
    let dismissed = plan(storage, &session_notifications_sql(true));
    for (name, plan) in [
        ("counts", &counts),
        ("notifications", &notices),
        ("drawer totals", &totals),
        ("drawer active", &active),
        ("drawer dismissed", &dismissed),
    ] {
        println!("-- {name}\n{plan}");
    }
    for plan in [&totals, &active, &dismissed] {
        assert!(plan.contains("notifications_by_session"), "{plan}");
    }
}

/// Real timings; run with
/// `cargo test -p klauvie-storage --release -- --ignored --nocapture overview_timing`.
#[test]
#[ignore = "timing measurement"]
fn overview_timing() {
    let default_windows = Sections {
        waiting: 200,
        review: 200,
        activity: 50,
        last_known: 200,
        other: 50,
    };
    let largest = Sections {
        waiting: MAX_OVERVIEW_WINDOW,
        review: MAX_OVERVIEW_WINDOW,
        activity: 200,
        last_known: MAX_OVERVIEW_WINDOW,
        other: 200,
    };
    for total in [100_i64, 1_000, 10_000] {
        let fixture = open();
        let storage = &fixture.storage;
        let attention = total / 10;
        let review = total / 20;
        bulk(storage, "na-", attention, ATTENTION, 1_000);
        bulk(storage, "rr-", review, REVIEW, 2_000);
        bulk(storage, "act-", total - attention - review, ACTIVITY, 3_000);
        storage
            .connection
            .execute(
                "UPDATE sessions SET lifecycle = 1 WHERE id % 20 = 0 AND state = 1",
                [],
            )
            .unwrap();
        let sessions: Vec<(i64, String)> = storage
            .connection
            .prepare("SELECT provider, provider_session_id FROM sessions WHERE state IN (2, 3)")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect();
        for (provider, id) in &sessions {
            notify(storage, *provider, id, 1, false, false);
            notify(storage, *provider, id, 0, true, false);
        }
        // Live: every waiting and review session, then activity sessions up to the bound.
        let mut live = bulk_keys("na-", attention);
        live.extend(bulk_keys("rr-", review));
        live.extend(bulk_keys("act-", total - attention - review));
        live.truncate(MAX_LIVE_SESSIONS);
        // None, the former bound of 256 for comparison, and every key up to the bound.
        let mut sizes = vec![0, live.len().min(256), live.len()];
        sizes.dedup();
        for (name, windows) in [("default", default_windows), ("largest", largest)] {
            for live in sizes.iter().map(|&size| &live[..size]) {
                let runs = 20;
                let mut timings = Vec::new();
                for _ in 0..runs {
                    let start = Instant::now();
                    let overview = storage
                        .dashboard_overview(&OverviewRequest {
                            live,
                            provider: None,
                            windows,
                        })
                        .unwrap();
                    timings.push(start.elapsed());
                    assert_eq!(totals(&overview).iter().sum::<u64>(), total as u64);
                }
                timings.sort();
                println!(
                    "sessions={total} notifications={} windows={name} live={} min={:?} median={:?} max={:?}",
                    sessions.len() * 2,
                    live.len(),
                    timings[0],
                    timings[runs / 2],
                    timings[runs - 1]
                );
            }
        }
        let key = bulk_keys("na-", 1).remove(0);
        let runs = 20;
        let mut timings = Vec::new();
        for _ in 0..runs {
            let start = Instant::now();
            storage.session_notifications(&key, 50, 50).unwrap();
            timings.push(start.elapsed());
        }
        timings.sort();
        println!(
            "sessions={total} drawer median={:?} max={:?}",
            timings[runs / 2],
            timings[runs - 1]
        );
    }
}
