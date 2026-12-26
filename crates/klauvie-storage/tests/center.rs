//! Notification centre: filters, search, status counts and bulk changes that keep sessions,
//! events and other notifications untouched.

use std::time::{Duration, UNIX_EPOCH};

use klauvie_core::{NotificationKind, SignalEvidence};
use klauvie_domain::{
    AgentState, AttentionContent, AttentionKind, EventIdentity, EventKind, NormalizedEvent,
    Provider, Session, SessionId, SessionKey, SessionLifecycle, SessionMetadata, WorkspaceId,
    content::{
        ContentText, PermissionOperation, PermissionSummary, Question, QuestionOption, QuestionSet,
    },
};
use klauvie_storage::{
    BULK_CHUNK, BackupOutcome, BulkAction, BulkTarget, CenterFilter, CenterSearch, DismissalFilter,
    EventInsert, HistoryFilter, MAX_WAITING_LOOKUP, NotificationHistoryFilter, ReadFilter, Storage,
    StorageError,
};

fn text(raw: &str) -> ContentText {
    ContentText::bounded(raw, 400).unwrap().0
}

fn question(about: &str, option: &str) -> AttentionContent {
    let first = Question::new(
        Some(text("Header")),
        text(about),
        vec![QuestionOption {
            label: text(option),
            description: Some(text("Detail")),
        }],
        None,
    )
    .0;
    AttentionContent::Questions(QuestionSet::new(vec![first], true).unwrap())
}

fn permission(detail: &str) -> AttentionContent {
    AttentionContent::Permission(PermissionSummary {
        tool: ContentText::identifier("Bash", 64).unwrap(),
        operation: PermissionOperation::Command,
        target: None,
        program: ContentText::identifier("git", 32),
        detail: Some(text(detail)),
        truncated: false,
    })
}

struct Fixture {
    _root: tempfile::TempDir,
    storage: Storage,
    clock: u64,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    Fixture {
        storage: Storage::open(root.path().join("data")).unwrap(),
        _root: root,
        clock: 100,
    }
}

fn key(provider: Provider, id: &str) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(id).unwrap(),
    }
}

fn workspace(name: &str) -> WorkspaceId {
    WorkspaceId::new(name).unwrap()
}

impl Fixture {
    fn notify(
        &mut self,
        key: &SessionKey,
        workspace: Option<&str>,
        kind: AttentionKind,
        content: Option<&AttentionContent>,
    ) -> i64 {
        self.clock += 10;
        let at = UNIX_EPOCH + Duration::from_secs(self.clock);
        let metadata = SessionMetadata {
            configuration: None,
            workspace: workspace.map(self::workspace),
        };
        let event = NormalizedEvent {
            provider: key.provider,
            session_id: Some(key.session_id.clone()),
            metadata: metadata.clone(),
            kind: EventKind::Attention(kind),
            identity: EventIdentity::Missing,
            received_at: at,
            trusted_occurred_at: None,
            trusted_sequence: None,
            turn: None,
            agents: Default::default(),
            asks_in_text: false,
        };
        let session = Session {
            key: key.clone(),
            metadata,
            lifecycle: SessionLifecycle::Observed,
            state: AgentState::NeedsAttention(kind),
            last_seen_at: at,
            state_changed_at: Some(at),
            last_activity: None,
            agents: Vec::new(),
            tasks: Vec::new(),
        };
        let key = key.clone();
        self.storage
            .transaction(|tx| {
                tx.save_session(&session)?;
                let EventInsert::Inserted(receipt) =
                    tx.insert_event(&event, SignalEvidence::LiveVerified)?
                else {
                    panic!("new event");
                };
                tx.insert_notification(receipt, &key, NotificationKind::NeedsAttention(kind), at)?;
                if let Some(content) = content {
                    tx.insert_notification_content(receipt, content)?;
                }
                Ok(receipt)
            })
            .unwrap()
    }

    fn change(
        &mut self,
        action: BulkAction,
        target: &BulkTarget,
    ) -> Result<klauvie_storage::BulkOutcome, StorageError> {
        self.storage
            .transaction(|tx| tx.change_notifications(action, target, BULK_CHUNK))
    }

    fn page(&self, filter: &CenterFilter) -> klauvie_storage::CenterPage {
        self.storage.notification_center(filter, 100).unwrap()
    }

    fn receipts(&self, filter: &CenterFilter) -> Vec<i64> {
        self.page(filter)
            .records
            .iter()
            .map(|record| record.notification.receipt_order)
            .collect()
    }
}

fn at(seconds: u64) -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

/// Six notifications over two providers and three workspaces; returns their receipts.
fn seeded(fixture: &mut Fixture) -> Vec<i64> {
    let alpha = key(Provider::Claude, "alpha");
    let beta = key(Provider::Codex, "beta");
    let gamma = key(Provider::Claude, "gamma");
    vec![
        fixture.notify(
            &alpha,
            Some("C:/work/alpha"),
            AttentionKind::Question,
            Some(&question("Which cache?", "SQLite")),
        ),
        fixture.notify(
            &beta,
            Some("C:/work/beta"),
            AttentionKind::Permission,
            Some(&permission("Push the branch")),
        ),
        fixture.notify(&alpha, Some("C:/work/alpha"), AttentionKind::Other, None),
        fixture.notify(
            &gamma,
            Some("C:/work/gamma"),
            AttentionKind::Question,
            Some(&question("Ship 100% today_now?", "Yes")),
        ),
        fixture.notify(&beta, Some("C:/work/beta"), AttentionKind::Question, None),
        fixture.notify(
            &key(Provider::Claude, "delta"),
            None,
            AttentionKind::Permission,
            None,
        ),
    ]
}

#[test]
fn lists_newest_first_with_workspace_and_content() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let page = fixture.page(&CenterFilter::default());

    let listed: Vec<_> = page
        .records
        .iter()
        .map(|record| record.notification.receipt_order)
        .collect();
    let mut expected = receipts.clone();
    expected.reverse();
    assert_eq!(listed, expected);
    assert_eq!(page.total, 6);
    assert!(!page.more);
    assert_eq!(page.through, receipts[5]);
    assert_eq!(
        page.records[5].workspace,
        Some(workspace("C:/work/alpha")),
        "oldest record belongs to alpha"
    );
    assert_eq!(page.records[0].workspace, None);
    assert!(page.records[5].notification.content.is_some());
    assert!(page.records[4].notification.content.is_some());
    assert!(page.records[0].notification.content.is_none());
}

#[test]
fn window_is_bounded_and_reports_more() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let page = fixture
        .storage
        .notification_center(&CenterFilter::default(), 2)
        .unwrap();
    assert_eq!(page.records.len(), 2);
    assert!(page.more);
    assert_eq!(page.total, 6);
    assert_eq!(page.records[0].notification.receipt_order, receipts[5]);
    assert!(matches!(
        fixture
            .storage
            .notification_center(&CenterFilter::default(), 0),
        Err(StorageError::InvalidInput(_))
    ));
    assert!(matches!(
        fixture
            .storage
            .notification_center(&CenterFilter::default(), 501),
        Err(StorageError::InvalidInput(_))
    ));
}

#[test]
fn status_counts_partition_dismissed_over_read_over_unread() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    fixture
        .change(
            BulkAction::MarkRead(at(1000)),
            &BulkTarget::Receipts(vec![receipts[0], receipts[1]]),
        )
        .unwrap();
    fixture
        .change(
            BulkAction::Dismiss(at(1000)),
            &BulkTarget::Receipts(vec![receipts[1], receipts[2]]),
        )
        .unwrap();

    let page = fixture.page(&CenterFilter::default());
    // 0 read; 1 read and dismissed; 2 dismissed only; 3..5 unread.
    assert_eq!(
        (page.counts.unread, page.counts.read, page.counts.dismissed),
        (3, 1, 2)
    );
    assert_eq!(page.totals, page.counts);

    let unread = CenterFilter {
        filter: NotificationHistoryFilter {
            read: ReadFilter::Unread,
            dismissal: DismissalFilter::Active,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(fixture.receipts(&unread).len(), 3);

    let dismissed = CenterFilter {
        filter: NotificationHistoryFilter {
            dismissal: DismissalFilter::Dismissed,
            ..Default::default()
        },
        ..Default::default()
    };
    let page = fixture.page(&dismissed);
    assert_eq!(page.total, 2);
    // The tab counts ignore the status filter, so the other tabs keep their numbers.
    assert_eq!(page.counts.unread, 3);

    // "Earlier": read or dismissed, whichever came first, and nothing unread. A dismissed note
    // that was never read lands here too, so nothing vanishes from both tabs.
    let earlier = CenterFilter {
        filter: NotificationHistoryFilter {
            read: ReadFilter::ReadOrDismissed,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut found = fixture.receipts(&earlier);
    found.sort_unstable();
    assert_eq!(found, [receipts[0], receipts[1], receipts[2]]);
    assert_eq!(fixture.page(&earlier).total, 3);
}

#[test]
fn provider_workspace_kind_and_date_filters_combine() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);

    let codex = CenterFilter {
        filter: NotificationHistoryFilter {
            history: HistoryFilter {
                provider: Some(Provider::Codex),
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(fixture.receipts(&codex), [receipts[4], receipts[1]]);

    let alpha = CenterFilter {
        workspaces: Some(vec![workspace("C:/work/alpha")]),
        ..Default::default()
    };
    assert_eq!(fixture.receipts(&alpha), [receipts[2], receipts[0]]);

    let none = CenterFilter {
        workspaces: Some(Vec::new()),
        ..Default::default()
    };
    assert!(fixture.receipts(&none).is_empty());

    let permissions = CenterFilter {
        filter: NotificationHistoryFilter {
            kind: Some(NotificationKind::NeedsAttention(AttentionKind::Permission)),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(fixture.receipts(&permissions), [receipts[5], receipts[1]]);

    // Receipt 3 was created at 140 s, receipt 4 at 150 s.
    let dated = CenterFilter {
        filter: NotificationHistoryFilter {
            history: HistoryFilter {
                since: Some(at(140)),
                until: Some(at(150)),
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(fixture.receipts(&dated), [receipts[3]]);

    let reversed = CenterFilter {
        filter: NotificationHistoryFilter {
            history: HistoryFilter {
                since: Some(at(200)),
                until: Some(at(100)),
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(matches!(
        fixture.storage.notification_center(&reversed, 10),
        Err(StorageError::InvalidInput(_))
    ));
}

fn search(text: &str, projects: Vec<WorkspaceId>) -> CenterFilter {
    CenterFilter {
        search: Some(CenterSearch {
            text: text.to_owned(),
            projects,
        }),
        ..Default::default()
    }
}

#[test]
fn search_reads_question_option_permission_and_project_text() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);

    assert_eq!(
        fixture.receipts(&search("which CACHE", Vec::new())),
        [receipts[0]]
    );
    assert_eq!(
        fixture.receipts(&search("sqlite", Vec::new())),
        [receipts[0]]
    );
    assert_eq!(
        fixture.receipts(&search("push the", Vec::new())),
        [receipts[1]]
    );
    assert_eq!(fixture.receipts(&search("bash", Vec::new())).len(), 1);
    assert_eq!(
        fixture.receipts(&search("beta", vec![workspace("C:/work/beta")])),
        [receipts[4], receipts[1]]
    );
    assert!(
        fixture
            .receipts(&search("nothing like it", Vec::new()))
            .is_empty()
    );
}

#[test]
fn search_treats_like_wildcards_literally() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    assert_eq!(fixture.receipts(&search("100%", Vec::new())), [receipts[3]]);
    assert_eq!(fixture.receipts(&search("today_now", Vec::new())).len(), 1);
    // `%` and `_` alone must not match everything.
    assert!(fixture.receipts(&search("%x%", Vec::new())).is_empty());
    assert!(fixture.receipts(&search("t_day", Vec::new())).is_empty());
    assert!(fixture.receipts(&search("\\", Vec::new())).is_empty());
    assert!(matches!(
        fixture
            .storage
            .notification_center(&search("   ", Vec::new()), 10),
        Err(StorageError::InvalidInput(_))
    ));
    assert!(matches!(
        fixture
            .storage
            .notification_center(&search(&"x".repeat(65), Vec::new()), 10),
        Err(StorageError::InvalidInput(_))
    ));
}

#[test]
fn projects_list_counts_newest_first() {
    let mut fixture = fixture();
    seeded(&mut fixture);
    let projects = fixture.storage.notification_projects().unwrap();
    let listed: Vec<_> = projects
        .iter()
        .map(|project| (project.workspace.as_str().to_owned(), project.notifications))
        .collect();
    assert_eq!(
        listed,
        [
            ("C:/work/beta".to_owned(), 2),
            ("C:/work/gamma".to_owned(), 1),
            ("C:/work/alpha".to_owned(), 2),
        ]
    );
}

#[test]
fn read_unread_and_dismiss_are_independent_and_idempotent() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let target = BulkTarget::Receipts(vec![receipts[0], receipts[0], receipts[1]]);

    let first = fixture
        .change(BulkAction::MarkRead(at(900)), &target)
        .unwrap();
    assert_eq!(first.affected, 2, "duplicates are applied once");
    let again = fixture
        .change(BulkAction::MarkRead(at(950)), &target)
        .unwrap();
    assert_eq!(again.affected, 0);
    let stored = fixture.storage.notification(receipts[0]).unwrap().unwrap();
    assert_eq!(stored.read_at, Some(at(900)), "first read time is kept");
    assert_eq!(stored.dismissed_at, None);

    let dismissed = fixture
        .change(
            BulkAction::Dismiss(at(960)),
            &BulkTarget::Receipts(vec![receipts[0]]),
        )
        .unwrap();
    assert_eq!(dismissed.affected, 1);
    let stored = fixture.storage.notification(receipts[0]).unwrap().unwrap();
    assert_eq!(
        stored.read_at,
        Some(at(900)),
        "dismissing keeps the read time"
    );

    let unread = fixture.change(BulkAction::MarkUnread, &target).unwrap();
    assert_eq!(unread.affected, 2);
    let stored = fixture.storage.notification(receipts[0]).unwrap().unwrap();
    assert_eq!(stored.read_at, None);
    assert_eq!(
        stored.dismissed_at,
        Some(at(960)),
        "unread keeps the dismissal"
    );
}

#[test]
fn delete_removes_notification_and_content_only() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let sessions_before = fixture
        .storage
        .session_history(&HistoryFilter::default(), None, Some(100))
        .unwrap()
        .records;
    let events_before = fixture
        .storage
        .event_history(&Default::default(), None, Some(100))
        .unwrap()
        .records;

    let outcome = fixture
        .change(
            BulkAction::Delete,
            &BulkTarget::Receipts(vec![receipts[0], receipts[3], 9_999]),
        )
        .unwrap();
    assert_eq!(outcome.affected, 2, "an unknown receipt is skipped");
    assert_eq!(outcome.removed, [receipts[0], receipts[3]]);

    assert!(fixture.storage.notification(receipts[0]).unwrap().is_none());
    assert!(fixture.storage.notification(receipts[3]).unwrap().is_none());
    assert!(fixture.storage.notification(receipts[1]).unwrap().is_some());
    // The content is gone with the notification: nothing left to find.
    assert!(
        fixture
            .receipts(&search("which cache", Vec::new()))
            .is_empty()
    );
    assert!(fixture.receipts(&search("100%", Vec::new())).is_empty());
    // Other content stays.
    assert_eq!(fixture.receipts(&search("push the", Vec::new())).len(), 1);

    let sessions_after = fixture
        .storage
        .session_history(&HistoryFilter::default(), None, Some(100))
        .unwrap()
        .records;
    let events_after = fixture
        .storage
        .event_history(&Default::default(), None, Some(100))
        .unwrap()
        .records;
    assert_eq!(sessions_before, sessions_after, "sessions are untouched");
    assert_eq!(events_before, events_after, "events are untouched");
    assert_eq!(fixture.page(&CenterFilter::default()).total, 4);
}

#[test]
fn deleted_notifications_do_not_live_on_in_routine_backups() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let made = fixture.storage.backup_if_due(at(900), || false).unwrap();
    assert!(matches!(made, BackupOutcome::Created(_)), "{made:?}");

    // Changes that delete nothing leave the backup alone.
    let first = BulkTarget::Receipts(vec![receipts[0]]);
    fixture
        .change(BulkAction::Dismiss(at(900)), &first)
        .unwrap();
    fixture
        .change(BulkAction::Delete, &BulkTarget::Receipts(vec![9_999]))
        .unwrap();
    assert_eq!(fixture.storage.routine_backups().unwrap().len(), 1);

    fixture.change(BulkAction::Delete, &first).unwrap();
    assert!(fixture.storage.routine_backups().unwrap().is_empty());
}

#[test]
fn matching_target_requires_an_upper_bound_and_ignores_later_notifications() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    assert!(matches!(
        fixture.change(
            BulkAction::Delete,
            &BulkTarget::Matching(CenterFilter::default())
        ),
        Err(StorageError::InvalidInput(_))
    ));

    let bound = fixture.page(&CenterFilter::default()).through;
    let late = fixture.notify(
        &key(Provider::Claude, "late"),
        Some("C:/work/late"),
        AttentionKind::Question,
        None,
    );
    let outcome = fixture
        .change(
            BulkAction::Delete,
            &BulkTarget::Matching(CenterFilter {
                through: Some(bound),
                ..Default::default()
            }),
        )
        .unwrap();
    assert_eq!(outcome.affected, receipts.len() as u64);
    assert!(!outcome.more);
    assert_eq!(fixture.receipts(&CenterFilter::default()), [late]);
}

#[test]
fn matching_target_follows_the_filter_and_is_chunked() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let beta = BulkTarget::Matching(CenterFilter {
        workspaces: Some(vec![workspace("C:/work/beta")]),
        through: Some(receipts[5]),
        ..Default::default()
    });
    let outcome = fixture
        .change(BulkAction::MarkRead(at(900)), &beta)
        .unwrap();
    assert_eq!(outcome.affected, 2);
    assert_eq!(fixture.page(&CenterFilter::default()).counts.read, 2);

    // A second run finds nothing left to change, so a loop over chunks always ends.
    let outcome = fixture
        .change(BulkAction::MarkRead(at(901)), &beta)
        .unwrap();
    assert_eq!(outcome.affected, 0);

    // A chunk limit smaller than the match reports `more`.
    let all = BulkTarget::Matching(CenterFilter {
        through: Some(receipts[5]),
        ..Default::default()
    });
    let outcome = fixture
        .storage
        .transaction(|tx| tx.change_notifications(BulkAction::Dismiss(at(902)), &all, 4))
        .unwrap();
    assert_eq!((outcome.affected, outcome.more), (4, true));
    let outcome = fixture
        .storage
        .transaction(|tx| tx.change_notifications(BulkAction::Dismiss(at(903)), &all, 4))
        .unwrap();
    assert_eq!((outcome.affected, outcome.more), (2, false));
}

#[test]
fn invalid_bulk_input_changes_nothing() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let too_many: Vec<i64> = (1..=501).collect();
    assert!(matches!(
        fixture.change(BulkAction::Delete, &BulkTarget::Receipts(too_many)),
        Err(StorageError::InvalidInput(_))
    ));
    assert!(matches!(
        fixture.change(
            BulkAction::Delete,
            &BulkTarget::Receipts(vec![receipts[0], -1])
        ),
        Err(StorageError::InvalidInput(_))
    ));
    assert!(matches!(
        fixture.storage.transaction(|tx| tx.change_notifications(
            BulkAction::Delete,
            &BulkTarget::Receipts(vec![receipts[0]]),
            0
        )),
        Err(StorageError::InvalidInput(_))
    ));
    assert_eq!(fixture.page(&CenterFilter::default()).total, 6);
}

#[test]
fn a_failing_transaction_rolls_every_change_back() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    let result: Result<(), StorageError> = fixture.storage.transaction(|tx| {
        tx.change_notifications(
            BulkAction::Delete,
            &BulkTarget::Receipts(receipts.clone()),
            500,
        )?;
        Err(StorageError::InvalidInput("forced"))
    });
    assert!(result.is_err());
    assert_eq!(fixture.page(&CenterFilter::default()).total, 6);
    assert!(fixture.receipts(&search("push the", Vec::new())).len() == 1);
}

#[test]
fn waiting_lookup_returns_only_unread_undismissed_notifications_with_their_workspace() {
    let mut fixture = fixture();
    let receipts = seeded(&mut fixture);
    fixture
        .change(
            BulkAction::MarkRead(at(1000)),
            &BulkTarget::Receipts(vec![receipts[0]]),
        )
        .unwrap();
    fixture
        .change(
            BulkAction::Dismiss(at(1000)),
            &BulkTarget::Receipts(vec![receipts[1]]),
        )
        .unwrap();
    fixture
        .change(BulkAction::Delete, &BulkTarget::Receipts(vec![receipts[2]]))
        .unwrap();

    let mut asked = receipts.clone();
    asked.extend([0, -4, 987_654]);
    let waiting = fixture.storage.waiting_notifications(&asked).unwrap();
    let found: Vec<_> = waiting.iter().map(|entry| entry.receipt_order).collect();
    assert_eq!(found, [receipts[3], receipts[4], receipts[5]]);
    assert_eq!(waiting[0].workspace, Some(workspace("C:/work/gamma")));
    assert_eq!(waiting[1].workspace, Some(workspace("C:/work/beta")));
    assert_eq!(waiting[2].workspace, None, "a session without a workspace");

    assert_eq!(fixture.storage.waiting_notifications(&[]).unwrap(), []);
}

#[test]
fn waiting_lookup_is_bounded() {
    let fixture = fixture();
    let too_many: Vec<i64> = (1..=MAX_WAITING_LOOKUP as i64 + 1).collect();
    assert!(matches!(
        fixture.storage.waiting_notifications(&too_many),
        Err(StorageError::InvalidInput(_))
    ));
    let limit: Vec<i64> = (1..=MAX_WAITING_LOOKUP as i64).collect();
    assert_eq!(fixture.storage.waiting_notifications(&limit).unwrap(), []);
}
