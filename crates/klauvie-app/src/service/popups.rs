//! The actor's side of desktop popups (KL-012). It feeds the pure `PopupDirector` from the
//! runtime's live notification queue, drops what is no longer worth a popup and reports what
//! the popup surface should show. Closing, timing out and holding a popup never mark, dismiss or
//! answer anything; only "Open" (`popup_open`) and a session that was really shown
//! (`popup_went`) mark that one notification read.
//!
//! With the main window open, a new notice is handed to it (`PopupEvent::InApp`) instead: every
//! notice, session or limit, is announced on exactly one surface.
//!
//! Only verified live events reach the queue the host keeps: after a restart it is empty, so
//! old records, last-known sessions and the startup snapshot never produce a popup.

use std::{
    collections::HashMap,
    time::{Instant, SystemTime},
};

use klauvie_core::{NotificationEvent, NotificationKind};
use klauvie_domain::{AgentState, AttentionKind, Provider, SessionKey, WorkspaceId};
use klauvie_integrations::{MaintenanceAction, RuntimeError, RuntimeHost};
use klauvie_storage::{MAX_WAITING_LOOKUP, RaisedUsageNotice, WaitingNotification};

use super::{Actor, PopupFn, until_deadline};
use crate::{
    AppError,
    dto::{PopupEvent, PopupId, PopupKind, PopupView, PriorityView, Receipt},
    mapping,
    popup::{PopupDirector, PopupNotice, PopupSource, Pushed},
    project_name::project_name,
    show_session::SessionTarget,
    usage,
};

/// Live notices taken from the host per round. The host's queue holds at most 128.
const DRAIN_LIMIT: usize = 64;
/// Rounds per sync, so a flood cannot hold the actor away from its requests.
const DRAIN_ROUNDS: usize = 2;
/// Limit notices taken per sync. One reading raises at most one per window.
const LIMIT_DRAIN: usize = 16;

pub(super) struct Popups {
    callback: PopupFn,
    director: PopupDirector,
    /// What the surface was last told, so only real changes are reported.
    shown: Option<PopupView>,
    /// The notification whose session the user is being taken to.
    going: Option<PopupId>,
}

impl Popups {
    pub(super) fn new(callback: PopupFn) -> Self {
        Self {
            callback,
            director: PopupDirector::new(),
            shown: None,
            going: None,
        }
    }

    /// Queues a notice for a popup, or hands it to the open main window.
    fn announce(&mut self, notice: PopupNotice, now: Instant) {
        if let Pushed::InApp(view) = self.director.push(notice, now) {
            (self.callback)(PopupEvent::InApp(view));
        }
    }

    fn publish(&mut self) {
        let view = self.director.view();
        if view != self.shown {
            self.shown.clone_from(&view);
            (self.callback)(match view {
                Some(view) => PopupEvent::Show(view),
                None => PopupEvent::Hide,
            });
        }
    }
}

impl Actor {
    /// When the visible popup expires or the next one is due. None when only an event can
    /// change things: an idle popup layer costs no timer.
    pub(super) fn popup_wake(&self) -> Option<tokio::time::Instant> {
        let popups = self.popups.as_ref()?;
        let at = popups.director.next_wake(Instant::now())?;
        Some(tokio::time::Instant::from_std(at))
    }

    pub(super) fn popup_tick(&mut self) {
        if let Some(popups) = self.popups.as_mut() {
            popups.director.tick(Instant::now());
            popups.publish();
        }
    }

    pub(super) fn popup_current(&self) -> Option<PopupView> {
        self.popups.as_ref()?.director.view()
    }

    /// "Open" names the visible popup. The popup closes and that one notification is marked
    /// read: the user went to it. The receipt is vouched for by the popup layer itself (it is
    /// the visible, stored, unread notice), so the dashboard's receipt lists are not needed.
    /// A failed write leaves the notification unread in the centre; the open still succeeds.
    /// A limit notice has nothing to mark, it only closes.
    pub(super) async fn popup_open(
        &mut self,
        id: PopupId,
        deadline: Instant,
    ) -> Result<(), AppError> {
        // Without a running host nothing can have been shown.
        let (Some(host), Some(popups)) = (self.host.as_deref(), self.popups.as_mut()) else {
            return Err(AppError::NotFound);
        };
        open(host, popups, id, deadline).await
    }

    /// "Go to session" names the visible popup, never a session: the session is the one the
    /// runtime announced with that notification. Nothing is marked read yet; the popup waits.
    pub(super) fn popup_go(&mut self, id: PopupId) -> Result<SessionTarget, AppError> {
        let popups = self.popups.as_mut().ok_or(AppError::NotFound)?;
        let (key, workspace) = go(popups, id).ok_or(AppError::NotFound)?;
        Ok(self.target(
            key,
            workspace.map(|workspace| workspace.as_str().to_owned()),
        ))
    }

    /// How `popup_go` ended. Shown: the popup closes and its notification is marked read, as with
    /// "Open". Not shown: the popup stays for the reason and the notification stays unread.
    pub(super) async fn popup_went(
        &mut self,
        id: PopupId,
        shown: bool,
        deadline: Instant,
    ) -> Result<(), AppError> {
        let (Some(host), Some(popups)) = (self.host.as_deref(), self.popups.as_mut()) else {
            return Err(AppError::NotFound);
        };
        went(host, popups, id, shown, deadline).await
    }

    /// The main window is open (`true`): popups stop and the queue is dropped. Closing the
    /// window brings nothing back. In-app notifications are not affected.
    pub(super) fn popup_suppress(&mut self, suppressed: bool) {
        if let Some(popups) = self.popups.as_mut() {
            popups.director.suppress(suppressed, Instant::now());
            popups.publish();
        }
    }

    /// A late or repeated close is harmless. The notification stays unread and undismissed.
    pub(super) fn popup_close(&mut self, id: PopupId) {
        if let Some(popups) = self.popups.as_mut() {
            popups.director.close(id, Instant::now());
            popups.publish();
        }
    }

    pub(super) fn popup_hold(&mut self, id: PopupId, held: bool) {
        if let Some(popups) = self.popups.as_mut() {
            popups.director.hold(id, held, Instant::now());
            popups.publish();
        }
    }

    /// Takes the host's new live notices and re-checks what is queued or showing. Runs after a
    /// data revision: a notification read, dismissed or deleted elsewhere, or a question
    /// answered in the terminal, leaves the popup layer here. Any failure shows nothing new.
    pub(super) async fn sync_popups(&mut self) {
        let deadline = Instant::now() + self.config.read_timeout;
        let (Some(host), Some(popups)) = (self.host.as_deref(), self.popups.as_mut()) else {
            return;
        };
        sync(host, popups, deadline).await;
    }
}

/// What the popup layer needs from the runtime. `RuntimeHost` is the only real source; the
/// seam lets tests drive the same logic with synthetic notices.
trait Live {
    /// The next verified live notification, oldest first.
    fn next_notice(&self) -> Option<NotificationEvent>;
    /// Whether the session is still waiting for the user.
    fn needs_user(&self, session: &SessionKey) -> bool;
    /// Whether nothing shows that the session works again after its finished turn. A session that
    /// is no longer live did not start a new turn.
    fn is_finished(&self, session: &SessionKey) -> bool;
    /// Stored, unread and undismissed notifications among `receipts`.
    async fn waiting(&self, receipts: Vec<i64>) -> Result<Vec<WaitingNotification>, RuntimeError>;
    /// Marks one stored notification read at `at`.
    async fn mark_read(&self, receipt: i64, at: SystemTime) -> Result<(), RuntimeError>;
    /// The next limit notice this run raised, oldest first.
    fn next_limit(&self) -> Option<RaisedUsageNotice>;
    /// Whether limits of more than one account of this provider are stored.
    async fn several_accounts(&self, provider: Provider) -> Result<bool, RuntimeError>;
}

impl Live for RuntimeHost {
    fn next_notice(&self) -> Option<NotificationEvent> {
        self.next_live_notification()
    }

    fn needs_user(&self, session: &SessionKey) -> bool {
        self.live_session(session)
            .is_some_and(|session| matches!(session.state, AgentState::NeedsAttention(_)))
    }

    fn is_finished(&self, session: &SessionKey) -> bool {
        self.live_session(session)
            .is_none_or(|session| session.state == AgentState::ReadyToReview)
    }

    async fn waiting(&self, receipts: Vec<i64>) -> Result<Vec<WaitingNotification>, RuntimeError> {
        self.waiting_notifications(receipts).await
    }

    async fn mark_read(&self, receipt: i64, at: SystemTime) -> Result<(), RuntimeError> {
        self.maintenance(MaintenanceAction::MarkRead { receipt, at })
            .await
            .map(|_| ())
    }

    fn next_limit(&self) -> Option<RaisedUsageNotice> {
        self.next_usage_notice()
    }

    async fn several_accounts(&self, provider: Provider) -> Result<bool, RuntimeError> {
        let overview = self.usage().await?;
        let accounts = overview.accounts.iter();
        Ok(accounts
            .filter(|record| record.provider == provider)
            .count()
            > 1)
    }
}

/// The user opened the visible popup: it closes, then that one receipt is marked read.
async fn open(
    source: &impl Live,
    popups: &mut Popups,
    id: PopupId,
    deadline: Instant,
) -> Result<(), AppError> {
    if !popups.director.is_showing(id) {
        return Err(AppError::NotFound);
    }
    visited(source, popups, id, deadline).await;
    Ok(())
}

/// The session behind the visible popup. None for a limit or a popup that already ended.
fn go(popups: &mut Popups, id: PopupId) -> Option<(SessionKey, Option<WorkspaceId>)> {
    let PopupSource::Session { key, workspace } = popups.director.go(id, Instant::now())?.source
    else {
        return None;
    };
    popups.going = Some(id);
    Some((key, workspace))
}

/// Only the popup that `go` accepted can end this way, also when it was closed meanwhile.
async fn went(
    source: &impl Live,
    popups: &mut Popups,
    id: PopupId,
    shown: bool,
    deadline: Instant,
) -> Result<(), AppError> {
    if popups.going != Some(id) {
        return Err(AppError::NotFound);
    }
    popups.going = None;
    if shown {
        visited(source, popups, id, deadline).await;
    } else {
        popups.director.stay(id, Instant::now());
    }
    Ok(())
}

/// The user went to what the popup announced: it closes and its receipt is marked read.
async fn visited(source: &impl Live, popups: &mut Popups, id: PopupId, deadline: Instant) {
    popups.director.close(id, Instant::now());
    popups.publish();
    let PopupId::Notification(receipt) = id else {
        return;
    };
    // The time comes from this process, never from the UI. A failed write leaves the
    // notification unread in the centre, which is the safe outcome; the open still succeeds.
    let at = SystemTime::now();
    let _ = until_deadline(deadline, || source.mark_read(receipt.get(), at)).await;
}

async fn sync(source: &impl Live, popups: &mut Popups, deadline: Instant) {
    for _ in 0..DRAIN_ROUNDS {
        let mut fresh = Vec::new();
        while fresh.len() < DRAIN_LIMIT {
            let Some(event) = source.next_notice() else {
                break;
            };
            fresh.push(event);
        }
        let drained = fresh.len();
        sync_round(source, popups, fresh, deadline).await;
        if drained < DRAIN_LIMIT {
            break;
        }
    }
    for _ in 0..LIMIT_DRAIN {
        let Some(raised) = source.next_limit() else {
            break;
        };
        announce_limit(source, popups, &raised, deadline).await;
    }
    popups.director.tick(Instant::now());
    popups.publish();
}

/// Shows one limit notice on exactly one surface: the main window when it is open, else a
/// popup. Storage raises each notice once, so nothing here repeats one.
async fn announce_limit(
    source: &impl Live,
    popups: &mut Popups,
    raised: &RaisedUsageNotice,
    deadline: Instant,
) {
    // Unknown is treated as one account: "Account 1" alone would only raise questions.
    let several = raised.ordinal > 1
        || until_deadline(deadline, || source.several_accounts(raised.provider))
            .await
            .unwrap_or(false);
    // A time outside the contract's range cannot be shown; the limits area leaves it out too.
    let Ok(limit) = usage::notice(raised, several) else {
        return;
    };
    popups.announce(
        PopupNotice {
            id: PopupId::Limit(raised.id),
            priority: PriorityView::P2,
            kind: limit.kind.into(),
            provider: limit.provider,
            project: None,
            source: PopupSource::Limit(limit),
        },
        Instant::now(),
    );
}

async fn sync_round(
    source: &impl Live,
    popups: &mut Popups,
    fresh: Vec<NotificationEvent>,
    deadline: Instant,
) {
    // A notice whose session has moved on is not shown, drained now or waiting: a P1 that no
    // longer needs the user, or a finished turn whose session works again.
    let fresh: Vec<NotificationEvent> = fresh
        .into_iter()
        .filter(|event| is_current(source, event.kind, &event.session))
        .collect();
    let mut receipts = popups.director.receipts();
    receipts.extend(
        fresh
            .iter()
            .filter_map(|event| i64::try_from(event.receipt_order).ok()),
    );
    if receipts.is_empty() {
        return;
    }
    let Ok(found) = lookup(source, &receipts, deadline).await else {
        // Without the storage state nothing new is shown; the centre still lists everything.
        return;
    };
    let now = Instant::now();
    popups.director.retain_all(
        |notice| match (&notice.source, notice.id.receipt()) {
            (PopupSource::Session { key, .. }, Some(receipt)) => {
                found.contains_key(&receipt.get())
                    && if notice.is_urgent() {
                        source.needs_user(key)
                    } else {
                        source.is_finished(key)
                    }
            }
            // A limit is not a stored notification: nothing elsewhere can answer it.
            _ => true,
        },
        now,
    );
    for event in fresh {
        let Some(receipt) = i64::try_from(event.receipt_order)
            .ok()
            .and_then(|value| Receipt::new(value).ok())
        else {
            continue;
        };
        let Some(workspace) = found.get(&receipt.get()) else {
            continue;
        };
        popups.announce(notice(receipt, &event, workspace.as_ref()), now);
    }
    popups.director.tick(now);
}

fn is_current(source: &impl Live, kind: NotificationKind, session: &SessionKey) -> bool {
    match kind {
        NotificationKind::NeedsAttention(_) => source.needs_user(session),
        NotificationKind::ReadyToReview => source.is_finished(session),
    }
}

fn notice(
    receipt: Receipt,
    event: &NotificationEvent,
    workspace: Option<&WorkspaceId>,
) -> PopupNotice {
    let (priority, kind) = match event.kind {
        NotificationKind::NeedsAttention(AttentionKind::Question) => {
            (PriorityView::P1, PopupKind::Question)
        }
        NotificationKind::NeedsAttention(AttentionKind::Permission) => {
            (PriorityView::P1, PopupKind::Permission)
        }
        NotificationKind::NeedsAttention(AttentionKind::Other) => {
            (PriorityView::P1, PopupKind::OtherAttention)
        }
        NotificationKind::ReadyToReview => (PriorityView::P2, PopupKind::ReadyToReview),
    };
    PopupNotice {
        id: PopupId::Notification(receipt),
        priority,
        kind,
        provider: mapping::provider_view(event.session.provider),
        project: workspace.and_then(|workspace| project_name(workspace.as_str())),
        source: PopupSource::Session {
            key: event.session.clone(),
            workspace: workspace.cloned(),
        },
    }
}

/// Storage state of the receipts that are still unread and undismissed, in chunks the
/// storage accepts. The value is the session's workspace.
async fn lookup(
    source: &impl Live,
    receipts: &[i64],
    deadline: Instant,
) -> Result<HashMap<i64, Option<WorkspaceId>>, AppError> {
    let mut found = HashMap::new();
    for chunk in receipts.chunks(MAX_WAITING_LOOKUP) {
        let waiting = until_deadline(deadline, || source.waiting(chunk.to_vec())).await?;
        found.extend(
            waiting
                .into_iter()
                .map(|entry| (entry.receipt_order, entry.workspace)),
        );
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        collections::{HashSet, VecDeque},
        sync::{Arc, Mutex},
        time::Duration,
    };

    use klauvie_domain::{SessionId, UsageLevel, UsageNotice, UsagePeriod, UsageWindow, UsedShare};

    use super::*;

    fn id(receipt: i64) -> PopupId {
        PopupId::Notification(Receipt::new(receipt).expect("positive receipt"))
    }

    #[derive(Default)]
    struct Fake {
        queue: RefCell<VecDeque<NotificationEvent>>,
        /// Receipts stored, unread and undismissed, with their workspace.
        waiting: RefCell<HashMap<i64, Option<WorkspaceId>>>,
        needing: RefCell<HashSet<String>>,
        /// Sessions that work again after a finished turn.
        working: RefCell<HashSet<String>>,
        failing: RefCell<bool>,
        /// Receipts the popup layer marked read.
        marked: RefCell<Vec<i64>>,
        mark_failing: RefCell<bool>,
        limits: RefCell<VecDeque<RaisedUsageNotice>>,
        several: bool,
    }

    impl Live for Fake {
        fn next_notice(&self) -> Option<NotificationEvent> {
            self.queue.borrow_mut().pop_front()
        }

        fn needs_user(&self, session: &SessionKey) -> bool {
            self.needing.borrow().contains(session.session_id.as_str())
        }

        fn is_finished(&self, session: &SessionKey) -> bool {
            !self.working.borrow().contains(session.session_id.as_str())
        }

        async fn waiting(
            &self,
            receipts: Vec<i64>,
        ) -> Result<Vec<WaitingNotification>, RuntimeError> {
            assert!(receipts.len() <= MAX_WAITING_LOOKUP, "lookup is chunked");
            if *self.failing.borrow() {
                return Err(RuntimeError::NotRunning);
            }
            let waiting = self.waiting.borrow();
            Ok(receipts
                .into_iter()
                .filter_map(|receipt| {
                    waiting.get(&receipt).map(|workspace| WaitingNotification {
                        receipt_order: receipt,
                        workspace: workspace.clone(),
                    })
                })
                .collect())
        }

        async fn mark_read(&self, receipt: i64, _at: SystemTime) -> Result<(), RuntimeError> {
            if *self.mark_failing.borrow() {
                return Err(RuntimeError::NotRunning);
            }
            self.marked.borrow_mut().push(receipt);
            self.waiting.borrow_mut().remove(&receipt);
            Ok(())
        }

        fn next_limit(&self) -> Option<RaisedUsageNotice> {
            self.limits.borrow_mut().pop_front()
        }

        async fn several_accounts(&self, _provider: Provider) -> Result<bool, RuntimeError> {
            Ok(self.several)
        }
    }

    impl Fake {
        fn key(session: &str) -> SessionKey {
            SessionKey {
                provider: Provider::Claude,
                session_id: SessionId::new(session).unwrap(),
            }
        }

        /// A stored, unread notification that the runtime also announced live.
        fn announce(&self, receipt: u64, session: &str, kind: NotificationKind) {
            self.waiting.borrow_mut().insert(
                receipt as i64,
                Some(WorkspaceId::new(r"C:\work\demo-repo").unwrap()),
            );
            if matches!(kind, NotificationKind::NeedsAttention(_)) {
                self.needing.borrow_mut().insert(session.to_owned());
            }
            self.queue.borrow_mut().push_back(NotificationEvent {
                session: Self::key(session),
                receipt_order: receipt,
                kind,
            });
        }
    }

    const QUESTION: NotificationKind = NotificationKind::NeedsAttention(AttentionKind::Question);
    const REVIEW: NotificationKind = NotificationKind::ReadyToReview;

    fn popups() -> (Popups, Arc<Mutex<Vec<PopupEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let popups = Popups::new(Box::new(move |event| sink.lock().unwrap().push(event)));
        (popups, events)
    }

    fn run(source: &Fake, popups: &mut Popups) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(sync(
            source,
            popups,
            Instant::now() + Duration::from_secs(5),
        ));
    }

    fn visible(popups: &Popups) -> Option<i64> {
        popups.director.view()?.id.receipt().map(Receipt::get)
    }

    #[test]
    fn nothing_queued_means_nothing_shows_and_nothing_is_reported() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        // Old records and last-known state exist, but the live queue is empty.
        source
            .waiting
            .borrow_mut()
            .insert(1, Some(WorkspaceId::new("repo").unwrap()));
        run(&source, &mut popups);
        assert_eq!(visible(&popups), None);
        assert!(events.lock().unwrap().is_empty());
    }

    #[test]
    fn a_live_question_shows_kind_provider_and_project_only() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(5, "s1", QUESTION);
        run(&source, &mut popups);
        let view = popups.director.view().unwrap();
        assert_eq!(view.id, id(5));
        assert_eq!(view.priority, PriorityView::P1);
        assert_eq!(view.kind, PopupKind::Question);
        assert_eq!(view.project.as_deref(), Some("demo-repo"));
        assert_eq!(view.more, 0);
        assert_eq!(*events.lock().unwrap(), [PopupEvent::Show(view)]);
    }

    #[test]
    fn ready_to_review_is_a_p2_popup_and_never_says_completed() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(7, "s2", REVIEW);
        run(&source, &mut popups);
        let view = popups.director.view().unwrap();
        assert_eq!(view.priority, PriorityView::P2);
        assert_eq!(view.kind, PopupKind::ReadyToReview);
    }

    #[test]
    fn a_p1_resolved_before_it_shows_is_dropped_and_p2_is_kept() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "busy", REVIEW);
        source.announce(2, "answered", QUESTION);
        // The user answered in the terminal before the popup layer looked.
        source.needing.borrow_mut().remove("answered");
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1]);
    }

    #[test]
    fn a_finished_turn_is_withdrawn_when_its_session_works_again() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", REVIEW);
        source.announce(2, "b", REVIEW);
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1, 2]);
        // A new turn starts in the visible one's session, then in the queued one's.
        source.working.borrow_mut().insert("a".to_owned());
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [2]);
        source.working.borrow_mut().insert("b".to_owned());
        run(&source, &mut popups);
        assert_eq!(visible(&popups), None);
        // One that is outdated before the popup layer looks never shows.
        source.announce(3, "a", REVIEW);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), None);
    }

    #[test]
    fn a_waiting_p1_resolved_while_queued_leaves_the_queue_on_the_next_sync() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", QUESTION);
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1, 2]);
        source.needing.borrow_mut().remove("b");
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1]);
    }

    #[test]
    fn a_notification_read_dismissed_or_deleted_elsewhere_closes_its_popup() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", QUESTION);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), Some(1));
        // Marked read in the main window: no longer unread.
        source.waiting.borrow_mut().remove(&1);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), None);
        assert_eq!(events.lock().unwrap().last(), Some(&PopupEvent::Hide));
        // Deleted while waiting: gone from the queue as well.
        source.waiting.borrow_mut().remove(&2);
        run(&source, &mut popups);
        assert!(popups.director.is_idle());
    }

    #[test]
    fn a_failed_lookup_shows_nothing_new_and_keeps_what_was_visible() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        *source.failing.borrow_mut() = true;
        source.announce(2, "b", QUESTION);
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1], "fail-safe: no new popup");
        // The notice was taken from the queue; it is not replayed later.
        *source.failing.borrow_mut() = false;
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1]);
    }

    #[test]
    fn the_same_receipt_is_never_shown_twice() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        source.queue.borrow_mut().push_back(NotificationEvent {
            session: Fake::key("a"),
            receipt_order: 1,
            kind: QUESTION,
        });
        run(&source, &mut popups);
        assert_eq!(popups.director.receipts(), [1]);
        assert_eq!(events.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_burst_stays_bounded_and_the_lookup_is_chunked() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        for receipt in 1..=100u64 {
            source.announce(receipt, &format!("s{receipt}"), REVIEW);
        }
        run(&source, &mut popups);
        assert!(popups.director.receipts().len() <= crate::popup::QUEUE_LIMIT + 1);
        assert!(popups.director.view().unwrap().more >= 8);
    }

    #[test]
    fn closing_a_popup_changes_no_notification() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        popups.director.close(id(1), Instant::now());
        popups.publish();
        assert_eq!(visible(&popups), None);
        assert!(source.waiting.borrow().contains_key(&1), "still unread");
        assert!(source.marked.borrow().is_empty());
    }

    fn block_on<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn later() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    #[test]
    fn opening_the_visible_popup_closes_it_and_marks_only_that_receipt_read() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", REVIEW);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), Some(1));
        block_on(open(&source, &mut popups, id(1), later())).unwrap();
        assert_eq!(*source.marked.borrow(), [1]);
        assert_eq!(visible(&popups), None);
        assert_eq!(events.lock().unwrap().last(), Some(&PopupEvent::Hide));
        assert!(
            source.waiting.borrow().contains_key(&2),
            "the other stays unread"
        );
    }

    #[test]
    fn opening_a_popup_that_is_not_visible_marks_nothing() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", REVIEW);
        run(&source, &mut popups);
        // Receipt 2 waits, 9 never existed: neither may be marked through a popup.
        for receipt in [2, 9] {
            assert_eq!(
                block_on(open(&source, &mut popups, id(receipt), later())),
                Err(AppError::NotFound)
            );
        }
        assert!(source.marked.borrow().is_empty());
        assert_eq!(visible(&popups), Some(1));
    }

    #[test]
    fn a_failed_mark_still_opens_and_leaves_the_notification_unread() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        *source.mark_failing.borrow_mut() = true;
        block_on(open(&source, &mut popups, id(1), later())).unwrap();
        assert_eq!(visible(&popups), None, "the popup still closed");
        assert!(source.waiting.borrow().contains_key(&1), "still unread");
    }

    #[test]
    fn going_to_a_session_uses_the_one_that_was_announced_and_marks_it_after_it_was_shown() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        // Two sessions of the same project: only their ids tell them apart.
        source.announce(1, "a", REVIEW);
        source.announce(2, "b", REVIEW);
        run(&source, &mut popups);
        let (key, workspace) = go(&mut popups, id(1)).unwrap();
        assert_eq!(key, Fake::key("a"));
        assert_eq!(workspace.unwrap().as_str(), r"C:\work\demo-repo");
        assert!(source.marked.borrow().is_empty(), "nothing is read yet");
        assert_eq!(visible(&popups), Some(1));
        block_on(went(&source, &mut popups, id(1), true, later())).unwrap();
        assert_eq!(*source.marked.borrow(), [1]);
        assert_eq!(visible(&popups), None);
        assert_eq!(events.lock().unwrap().last(), Some(&PopupEvent::Hide));
    }

    #[test]
    fn a_session_that_was_not_shown_leaves_the_popup_and_the_notification() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        go(&mut popups, id(1)).unwrap();
        block_on(went(&source, &mut popups, id(1), false, later())).unwrap();
        assert!(source.marked.borrow().is_empty());
        assert_eq!(visible(&popups), Some(1));
        assert_eq!(events.lock().unwrap().len(), 1, "shown once, never hidden");
        assert!(go(&mut popups, id(1)).is_some(), "it can be tried again");
    }

    #[test]
    fn a_session_shown_after_its_popup_was_closed_is_still_read() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        go(&mut popups, id(1)).unwrap();
        popups.director.close(id(1), Instant::now());
        block_on(went(&source, &mut popups, id(1), true, later())).unwrap();
        assert_eq!(*source.marked.borrow(), [1]);
    }

    #[test]
    fn only_the_visible_notification_leads_to_a_session() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", QUESTION);
        raise(&source, 5, 91.0, UsageNotice::Reached(UsageLevel::Ninety));
        run(&source, &mut popups);
        // 2 and the limit wait, 9 never existed.
        for other in [id(2), id(9), PopupId::Limit(5)] {
            assert!(go(&mut popups, other).is_none());
            assert_eq!(
                block_on(went(&source, &mut popups, other, true, later())),
                Err(AppError::NotFound)
            );
        }
        // The visible one was never asked for, so its end cannot be claimed either.
        assert_eq!(
            block_on(went(&source, &mut popups, id(1), true, later())),
            Err(AppError::NotFound)
        );
        assert!(source.marked.borrow().is_empty());
        assert_eq!(visible(&popups), Some(1));
    }

    #[test]
    fn a_visible_limit_has_no_session_to_go_to() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        raise(&source, 5, 91.0, UsageNotice::Reached(UsageLevel::Ninety));
        run(&source, &mut popups);
        assert!(popups.director.is_showing(PopupId::Limit(5)));
        assert!(go(&mut popups, PopupId::Limit(5)).is_none());
    }

    #[test]
    fn timing_out_closing_or_holding_never_marks_anything() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", QUESTION);
        run(&source, &mut popups);
        let first = id(1);
        let now = Instant::now();
        popups.director.hold(first, true, now);
        popups.director.hold(first, false, now);
        popups.director.tick(now + crate::popup::P1_VISIBLE);
        popups.publish();
        popups.director.close(id(2), now);
        assert!(source.marked.borrow().is_empty());
        assert_eq!(source.waiting.borrow().len(), 2, "both still unread");
    }

    /// The notices handed to the open main window, in order.
    fn in_app(events: &Mutex<Vec<PopupEvent>>) -> Vec<PopupId> {
        let events = events.lock().unwrap();
        events
            .iter()
            .filter_map(|event| match event {
                PopupEvent::InApp(view) => Some(view.id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn with_the_main_window_open_only_a_current_unread_notice_is_announced_there() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        popups.director.suppress(true, Instant::now());
        source.announce(1, "answered", QUESTION);
        source.needing.borrow_mut().remove("answered");
        source.announce(2, "read", REVIEW);
        source.waiting.borrow_mut().remove(&2);
        source.announce(3, "a", QUESTION);
        source.announce(4, "b", QUESTION);
        run(&source, &mut popups);
        assert_eq!(in_app(&events), [id(3), id(4)]);
        assert!(popups.director.is_idle());
    }

    #[test]
    fn a_suppressed_layer_shows_nothing_and_replays_nothing_afterwards() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        source.announce(1, "a", QUESTION);
        source.announce(2, "b", REVIEW);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), Some(1));
        // The main window opens: the popup goes, the queue is dropped.
        popups.director.suppress(true, Instant::now());
        popups.publish();
        assert_eq!(visible(&popups), None);
        assert_eq!(events.lock().unwrap().last(), Some(&PopupEvent::Hide));
        // While it is open, a new live notification goes to it once and never to a popup.
        source.announce(3, "c", QUESTION);
        run(&source, &mut popups);
        run(&source, &mut popups);
        assert_eq!(visible(&popups), None);
        assert_eq!(in_app(&events), [id(3)]);
        let count = events.lock().unwrap().len();
        // The window goes back to the tray: nothing from before comes back.
        popups.director.suppress(false, Instant::now());
        popups
            .director
            .tick(Instant::now() + Duration::from_secs(60));
        popups.publish();
        assert_eq!(visible(&popups), None);
        assert_eq!(events.lock().unwrap().len(), count);
        assert!(source.marked.borrow().is_empty());
        assert_eq!(
            source.waiting.borrow().len(),
            3,
            "no notification was touched"
        );
        // Only a notification that arrives after the window went away shows again.
        source.announce(4, "d", QUESTION);
        run(&source, &mut popups);
        // (The short gap after the popup was cleared may still be running.)
        popups
            .director
            .tick(Instant::now() + Duration::from_secs(1));
        popups.publish();
        assert_eq!(visible(&popups), Some(4));
    }

    fn raise(source: &Fake, number: i64, percent: f64, notice: UsageNotice) {
        let period = UsagePeriod::from_minutes(300).unwrap();
        let used = UsedShare::from_percent(percent).unwrap();
        let resets = SystemTime::now() + Duration::from_secs(3600);
        source.limits.borrow_mut().push_back(RaisedUsageNotice {
            id: number,
            provider: Provider::Codex,
            ordinal: 1,
            window: UsageWindow::new(period, used, Some(resets), SystemTime::now()).unwrap(),
            notice,
        });
    }

    #[test]
    fn a_limit_notice_is_a_p2_popup_that_shows_once_and_marks_nothing() {
        let (mut popups, _) = popups();
        let source = Fake::default();
        let warning = UsageNotice::Reached(UsageLevel::Ninety);
        raise(&source, 5, 91.0, warning);
        // Limits do not need the notification lookup.
        *source.failing.borrow_mut() = true;
        run(&source, &mut popups);
        let view = popups.director.view().unwrap();
        assert_eq!(view.id, PopupId::Limit(5));
        assert_eq!(view.priority, PriorityView::P2);
        assert_eq!(view.kind, PopupKind::LimitWarning);
        let limit = view.limit.unwrap();
        assert_eq!((limit.used, limit.period_minutes), (9100, 300));
        assert_eq!(limit.account, None, "one account needs no number");
        block_on(open(&source, &mut popups, PopupId::Limit(5), later())).unwrap();
        assert!(popups.director.view().is_none());
        assert!(source.marked.borrow().is_empty());
        raise(&source, 5, 91.0, warning);
        run(&source, &mut popups);
        assert!(popups.director.is_idle(), "the same notice never repeats");
    }

    #[test]
    fn a_limit_stays_queued_while_questions_come_and_go() {
        let (mut popups, _) = popups();
        let source = Fake {
            several: true,
            ..Fake::default()
        };
        source.announce(1, "a", QUESTION);
        run(&source, &mut popups);
        raise(
            &source,
            1,
            100.0,
            UsageNotice::Reached(UsageLevel::Exhausted),
        );
        run(&source, &mut popups);
        assert_eq!(visible(&popups), Some(1), "the question stays");
        // Answered in the terminal: its popup goes, the limit is still worth saying.
        source.waiting.borrow_mut().clear();
        run(&source, &mut popups);
        let later = Instant::now() + Duration::from_secs(1);
        popups.director.tick(later);
        let view = popups.director.view().unwrap();
        assert_eq!(view.id, PopupId::Limit(1), "not mistaken for receipt 1");
        assert_eq!(view.kind, PopupKind::LimitReached);
        assert_eq!(view.limit.unwrap().account, Some(1));
    }

    #[test]
    fn with_the_main_window_open_a_limit_goes_there_and_never_to_a_popup() {
        let (mut popups, events) = popups();
        let source = Fake::default();
        popups.director.suppress(true, Instant::now());
        raise(&source, 9, 0.0, UsageNotice::Renewed);
        run(&source, &mut popups);
        let told = events.lock().unwrap().clone();
        assert!(matches!(&told[..], [PopupEvent::InApp(view)]
                if view.id == PopupId::Limit(9) && view.kind == PopupKind::LimitRenewed));
        popups.director.suppress(false, Instant::now());
        run(&source, &mut popups);
        popups
            .director
            .tick(Instant::now() + Duration::from_secs(60));
        assert!(popups.director.view().is_none());
        assert_eq!(events.lock().unwrap().len(), 1);
    }
}
