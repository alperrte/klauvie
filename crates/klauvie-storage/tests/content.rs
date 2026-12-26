//! Notification content written with a notification and read back on every notification read.

use std::time::{Duration, UNIX_EPOCH};

use klauvie_core::{NotificationKind, SignalEvidence};
use klauvie_domain::{
    AgentState, AttentionContent, AttentionKind, EventIdentity, EventKind, NormalizedEvent,
    Provider, Session, SessionId, SessionKey, SessionLifecycle, SessionMetadata,
    content::{
        ContentText, PermissionOperation, PermissionSummary, Question, QuestionOption, QuestionSet,
    },
};
use klauvie_storage::{
    EventInsert, NotificationHistoryFilter, NotificationView, Storage, StorageError,
};

fn text(raw: &str) -> ContentText {
    ContentText::bounded(raw, 400).unwrap().0
}

fn questions() -> AttentionContent {
    let first = Question::new(
        Some(text("Storage")),
        text("Which storage should the cache use?"),
        vec![
            QuestionOption {
                label: text("SQLite"),
                description: Some(text("One local file")),
            },
            QuestionOption {
                label: text("Memory"),
                description: None,
            },
        ],
        Some(true),
    )
    .0;
    let second = Question::new(None, text("Ship today?"), Vec::new(), None).0;
    AttentionContent::Questions(QuestionSet::new(vec![first, second], true).unwrap())
}

fn permission() -> AttentionContent {
    AttentionContent::Permission(PermissionSummary {
        tool: ContentText::identifier("Bash", 64).unwrap(),
        operation: PermissionOperation::Command,
        target: None,
        program: ContentText::identifier("git", 32),
        detail: Some(text("Push the branch")),
        truncated: false,
    })
}

struct Fixture {
    _root: tempfile::TempDir,
    storage: Storage,
    key: SessionKey,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let storage = Storage::open(root.path().join("data")).unwrap();
    Fixture {
        _root: root,
        storage,
        key: SessionKey {
            provider: Provider::Claude,
            session_id: SessionId::new("session").unwrap(),
        },
    }
}

impl Fixture {
    /// Inserts an attention event, its notification and optionally its content in one
    /// transaction, the way the event coordinator does.
    fn notify(
        &mut self,
        kind: AttentionKind,
        content: Option<&AttentionContent>,
    ) -> Result<i64, StorageError> {
        let event = NormalizedEvent {
            provider: self.key.provider,
            session_id: Some(self.key.session_id.clone()),
            metadata: SessionMetadata::default(),
            kind: EventKind::Attention(kind),
            identity: EventIdentity::Missing,
            received_at: UNIX_EPOCH + Duration::from_secs(100),
            trusted_occurred_at: None,
            trusted_sequence: None,
            turn: None,
            agents: Default::default(),
            asks_in_text: false,
        };
        let session = Session {
            key: self.key.clone(),
            metadata: SessionMetadata::default(),
            lifecycle: SessionLifecycle::Observed,
            state: AgentState::NeedsAttention(kind),
            last_seen_at: event.received_at,
            state_changed_at: Some(event.received_at),
            last_activity: None,
            agents: Vec::new(),
            tasks: Vec::new(),
        };
        let key = self.key.clone();
        self.storage.transaction(|tx| {
            tx.save_session(&session)?;
            let EventInsert::Inserted(receipt) =
                tx.insert_event(&event, SignalEvidence::LiveVerified)?
            else {
                panic!("new event");
            };
            tx.insert_notification(
                receipt,
                &key,
                NotificationKind::NeedsAttention(kind),
                event.received_at,
            )?;
            if let Some(content) = content {
                tx.insert_notification_content(receipt, content)?;
            }
            Ok(receipt)
        })
    }
}

#[test]
fn content_round_trips_through_every_notification_read() {
    let mut fixture = fixture();
    let asked = fixture
        .notify(AttentionKind::Question, Some(&questions()))
        .unwrap();
    let permitted = fixture
        .notify(AttentionKind::Permission, Some(&permission()))
        .unwrap();
    let plain = fixture.notify(AttentionKind::Question, None).unwrap();
    let storage = &fixture.storage;

    assert_eq!(
        storage.notification(asked).unwrap().unwrap().content,
        Some(questions())
    );
    assert_eq!(
        storage.notification(permitted).unwrap().unwrap().content,
        Some(permission())
    );
    assert_eq!(storage.notification(plain).unwrap().unwrap().content, None);

    let page = storage
        .notifications_after(NotificationView::Active, None, 10)
        .unwrap();
    let contents: Vec<_> = page.iter().map(|record| record.content.clone()).collect();
    assert_eq!(contents, [Some(questions()), Some(permission()), None]);

    let history = storage
        .notification_history(&NotificationHistoryFilter::default(), None, None)
        .unwrap();
    assert_eq!(history.records.len(), 3);
    for record in &history.records {
        let expected = match record.receipt_order {
            receipt if receipt == asked => Some(questions()),
            receipt if receipt == permitted => Some(permission()),
            _ => None,
        };
        assert_eq!(record.content, expected);
    }
}

#[test]
fn content_must_match_its_notification_and_fails_the_whole_transaction() {
    let mut fixture = fixture();
    // A permission summary cannot describe a question notification, nor the reverse.
    for (kind, content) in [
        (AttentionKind::Question, permission()),
        (AttentionKind::Permission, questions()),
        (AttentionKind::Other, questions()),
    ] {
        assert_eq!(
            fixture.notify(kind, Some(&content)),
            Err(StorageError::InvalidInput(
                "notification content association"
            ))
        );
    }
    // The failed transactions left no notification behind.
    assert!(
        fixture
            .storage
            .notifications_after(NotificationView::History, None, 10)
            .unwrap()
            .is_empty()
    );
}
