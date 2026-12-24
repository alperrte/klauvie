//! Popup lifecycle (KL-012): which live notification is shown now, which wait, and when each
//! one goes away. Pure state: it takes the time as an argument, owns no timer, window or I/O,
//! so every rule is testable without waiting. Presentation (the Tauri window, and later Vie)
//! only reacts to `view()`.
//!
//! Rules: one popup at a time; P1 (the user is needed) goes before P2 (ready to review) and
//! each priority keeps its arrival order; at most `QUEUE_LIMIT` wait, the rest only count; the
//! same notice never shows twice; a popup that closes or times out changes no notification.
//! A hold (pointer over the popup) is a lease, not a switch: it pauses the countdown only for
//! `HOLD_LEASE`, and every sign of life from the pointer renews it. A lost "pointer left" message
//! can therefore never keep a popup on screen.
//! While the user is being taken to the popup's session it stays (`GO_LEASE`), whatever the
//! pointer does. When that did not work it stays a little longer (`stay`), so the reason can be read.
//! While the main window is open the director is suppressed: nothing shows, the waiting queue is
//! dropped, and what arrives meanwhile goes to the main window instead (`Pushed::InApp`). It is
//! remembered as seen, so nothing replays afterwards.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use klauvie_domain::{SessionKey, WorkspaceId};

use crate::dto::{
    LimitNoticeView, PopupId, PopupKind, PopupView, PriorityView, ProviderView, Receipt,
};

/// Most notifications waiting behind the visible one. Further arrivals evict older ones or are
/// counted, never queued: the queue is bounded, the notification centre keeps everything.
pub const QUEUE_LIMIT: usize = 8;
/// Notices remembered after they were queued, so a repeat never shows again.
pub const SEEN_LIMIT: usize = 128;
/// A P1 popup (question, permission) stays long enough to notice and decide where to go.
pub const P1_VISIBLE: Duration = Duration::from_secs(10);
/// A P2 popup is a short nudge.
pub const P2_VISIBLE: Duration = Duration::from_secs(8);
/// A P2 popup is shown at least this long before a waiting P1 takes its place.
pub const P2_PREEMPTED_MIN: Duration = Duration::from_secs(2);
/// Pause between one popup leaving and the next arriving.
pub const GAP: Duration = Duration::from_millis(500);
/// A popup the pointer left gets at least this long again, never more than a fresh P1.
pub const RESUME_MIN: Duration = Duration::from_secs(3);
/// A hold pauses the countdown for this long unless the pointer shows life again. It is what
/// closes a popup whose "pointer left" message never arrived.
pub const HOLD_LEASE: Duration = Duration::from_secs(12);
/// Longest a popup waits for its session to be shown: a safety net for an answer that never
/// comes. The steps of `SessionOpener::show` add up to 26 s at most (8 s Codex, 8 s asking the
/// windows, 10 s opening); an answer ends the wait at once.
pub const GO_LEASE: Duration = Duration::from_secs(30);
/// Least time a popup stays after its session could not be shown: the reason must be readable.
pub const REASON_VISIBLE: Duration = Duration::from_secs(8);

/// Where a popup comes from, which decides when it is no longer worth showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupSource {
    /// The session itself, and the project folder it was last seen in.
    Session {
        key: SessionKey,
        workspace: Option<WorkspaceId>,
    },
    Limit(LimitNoticeView),
}

/// One live notification that may become a popup. It holds no provider content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupNotice {
    pub id: PopupId,
    pub priority: PriorityView,
    pub kind: PopupKind,
    pub provider: ProviderView,
    pub project: Option<String>,
    pub source: PopupSource,
}

impl PopupNotice {
    pub fn is_urgent(&self) -> bool {
        self.priority == PriorityView::P1
    }

    fn visible_for(&self) -> Duration {
        if self.is_urgent() {
            P1_VISIBLE
        } else {
            P2_VISIBLE
        }
    }

    /// The contract's form, with `more` notices waiting behind this one.
    fn view(&self, more: u32) -> PopupView {
        PopupView {
            id: self.id,
            priority: self.priority,
            kind: self.kind,
            provider: self.provider,
            project: self.project.clone(),
            limit: match &self.source {
                PopupSource::Session { .. } => None,
                PopupSource::Limit(limit) => Some(limit.clone()),
            },
            more,
        }
    }
}

/// What `push` did with a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushed {
    Queued,
    /// The receipt was queued before. Nothing changed.
    Duplicate,
    /// The queue was full and this notice did not make it. It stays in the centre.
    Dropped,
    /// The main window is open: this notice is the main window's to announce, once.
    InApp(PopupView),
}

struct Shown {
    notice: PopupNotice,
    since: Instant,
    /// None while the user holds the popup open.
    deadline: Option<Instant>,
    /// While held: when the lease ends and the countdown resumes by itself.
    hold_until: Option<Instant>,
    /// Time that was left when the hold began.
    left: Duration,
    /// The user is being taken to its session: neither the pointer nor a change elsewhere ends it.
    going: bool,
}

impl Shown {
    /// Ends a hold: the countdown continues from what was left, but not shorter than
    /// `RESUME_MIN`, counted from `from`.
    fn release(&mut self, from: Instant) {
        if self.deadline.is_none() {
            self.deadline = Some(from + self.left.max(RESUME_MIN));
        }
        self.hold_until = None;
        self.going = false;
    }

    fn pause(&mut self, now: Instant, lease: Duration) {
        if let Some(deadline) = self.deadline.take() {
            self.left = deadline.saturating_duration_since(now);
        }
        self.hold_until = Some(now + lease);
    }
}

#[derive(Default)]
pub struct PopupDirector {
    waiting: VecDeque<PopupNotice>,
    current: Option<Shown>,
    seen: VecDeque<PopupId>,
    /// Notices that did not fit since the queue was last idle. They only add to `more`.
    overflowed: u32,
    /// The next popup may not show before this.
    ready_at: Option<Instant>,
    /// The main window is open: no popup shows and nothing queues.
    suppressed: bool,
}

impl PopupDirector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a live notice. Call `tick` afterwards.
    pub fn push(&mut self, notice: PopupNotice, now: Instant) -> Pushed {
        if self.seen.contains(&notice.id) {
            return Pushed::Duplicate;
        }
        if self.seen.len() == SEEN_LIMIT {
            self.seen.pop_front();
        }
        self.seen.push_back(notice.id);
        if self.suppressed {
            return Pushed::InApp(notice.view(0));
        }

        if self.waiting.len() >= QUEUE_LIMIT {
            // Older P2 nudges go first. Without one, a new P2 is dropped and a new P1 replaces
            // the oldest waiting P1.
            if let Some(position) = self.waiting.iter().position(|waiting| !waiting.is_urgent()) {
                self.waiting.remove(position);
            } else if notice.is_urgent() {
                self.waiting.pop_front();
            } else {
                self.overflowed = self.overflowed.saturating_add(1);
                return Pushed::Dropped;
            }
            self.overflowed = self.overflowed.saturating_add(1);
        }
        let position = if notice.is_urgent() {
            self.waiting
                .iter()
                .position(|waiting| !waiting.is_urgent())
                .unwrap_or(self.waiting.len())
        } else {
            self.waiting.len()
        };
        self.waiting.insert(position, notice);
        self.hurry_p2(now);
        Pushed::Queued
    }

    /// Ends the visible popup when its time is up, and shows the next one when the gap has
    /// passed. Returns whether anything changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let before = self.view();
        if let Some(shown) = self.current.as_mut()
            && shown.hold_until.is_some_and(|lease| now >= lease)
        {
            let lease = shown.hold_until.unwrap_or(now);
            shown.release(lease);
        }
        if self
            .current
            .as_ref()
            .is_some_and(|shown| shown.deadline.is_some_and(|deadline| now >= deadline))
        {
            self.current = None;
            self.ready_at = Some(now + GAP);
        }
        if self.current.is_none()
            && !self.suppressed
            && self.ready_at.is_none_or(|ready| now >= ready)
            && let Some(notice) = self.waiting.pop_front()
        {
            let visible = notice.visible_for();
            self.current = Some(Shown {
                notice,
                since: now,
                deadline: Some(now + visible),
                hold_until: None,
                left: visible,
                going: false,
            });
            self.hurry_p2(now);
        }
        if self.current.is_none() && self.waiting.is_empty() {
            self.overflowed = 0;
        }
        self.view() != before
    }

    /// The user closed this popup. One that is not the visible one changes nothing.
    pub fn close(&mut self, id: PopupId, now: Instant) -> bool {
        if self.is_showing(id) {
            self.current = None;
            self.ready_at = Some(now + GAP);
            self.tick(now);
            true
        } else {
            false
        }
    }

    /// The pointer entered or moved over (`held`) or left the visible popup. A held popup does
    /// not expire for `HOLD_LEASE`; each repeated hold renews the lease.
    pub fn hold(&mut self, id: PopupId, held: bool, now: Instant) -> bool {
        let Some(shown) = self.current.as_mut().filter(|shown| shown.notice.id == id) else {
            return false;
        };
        if shown.going {
            return true;
        }
        if held {
            shown.pause(now, HOLD_LEASE);
        } else if shown.deadline.is_none() {
            shown.release(now);
        }
        self.hurry_p2(now);
        true
    }

    /// The user wants the session of the visible popup. The popup stays until `close` or `stay`,
    /// at most for `GO_LEASE`. None when it is not showing, has no session or is already going.
    pub fn go(&mut self, id: PopupId, now: Instant) -> Option<PopupNotice> {
        let shown = self
            .current
            .as_mut()
            .filter(|shown| shown.notice.id == id && !shown.going)?;
        if !matches!(shown.notice.source, PopupSource::Session { .. }) {
            return None;
        }
        shown.pause(now, GO_LEASE);
        shown.going = true;
        Some(shown.notice.clone())
    }

    /// The session was not shown: the popup keeps its place long enough to read why.
    pub fn stay(&mut self, id: PopupId, now: Instant) {
        if let Some(shown) = self
            .current
            .as_mut()
            .filter(|shown| shown.notice.id == id && shown.going)
        {
            shown.left = shown.left.max(REASON_VISIBLE);
            shown.release(now);
        }
    }

    /// The main window opened (`true`) or went away (`false`). Opening closes the visible popup
    /// and drops every waiting one; their receipts are already remembered as seen, so closing
    /// the window brings nothing back. Returns whether the visible popup changed.
    pub fn suppress(&mut self, suppressed: bool, now: Instant) -> bool {
        if self.suppressed == suppressed {
            return false;
        }
        self.suppressed = suppressed;
        if !suppressed {
            return false;
        }
        self.waiting.clear();
        self.overflowed = 0;
        let had_popup = self.current.take().is_some();
        self.ready_at = Some(now + GAP);
        had_popup
    }

    /// Keeps only the waiting notices `keep` accepts: the way a P1 that was answered elsewhere
    /// before it was shown leaves the queue. The visible popup is not touched.
    pub fn retain_waiting(&mut self, mut keep: impl FnMut(&PopupNotice) -> bool) {
        self.waiting.retain(|notice| keep(notice));
        if self.current.is_none() && self.waiting.is_empty() {
            self.overflowed = 0;
        }
    }

    /// Like `retain_waiting`, and the visible popup goes too when `keep` refuses it: the
    /// notification was read, dismissed or deleted in the meantime.
    pub fn retain_all(&mut self, mut keep: impl FnMut(&PopupNotice) -> bool, now: Instant) {
        if self
            .current
            .as_ref()
            .is_some_and(|shown| !shown.going && !keep(&shown.notice))
        {
            self.current = None;
            self.ready_at = Some(now + GAP);
        }
        self.retain_waiting(keep);
        self.tick(now);
    }

    /// The popup showing now, with how many wait behind it.
    pub fn view(&self) -> Option<PopupView> {
        let shown = self.current.as_ref()?;
        let more = u32::try_from(self.waiting.len())
            .unwrap_or(u32::MAX)
            .saturating_add(self.overflowed);
        Some(shown.notice.view(more))
    }

    pub fn is_showing(&self, id: PopupId) -> bool {
        self.current
            .as_ref()
            .is_some_and(|shown| shown.notice.id == id)
    }

    /// Receipts of the visible and the waiting notifications. A limit notice has none.
    pub fn receipts(&self) -> Vec<i64> {
        self.current
            .iter()
            .map(|shown| &shown.notice)
            .chain(&self.waiting)
            .filter_map(|notice| notice.id.receipt())
            .map(Receipt::get)
            .collect()
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.current.is_none() && self.waiting.is_empty()
    }

    /// When `tick` next has something to do, or None when only a new event can change things.
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        match &self.current {
            Some(shown) => shown.deadline.or(shown.hold_until),
            None if self.waiting.is_empty() => None,
            None => Some(self.ready_at.map_or(now, |ready| ready.max(now))),
        }
    }

    /// A waiting P1 shortens a P2 nudge that is still running, once it was visible a moment.
    fn hurry_p2(&mut self, now: Instant) {
        let urgent_waiting = self.waiting.front().is_some_and(PopupNotice::is_urgent);
        if let Some(shown) = self.current.as_mut()
            && urgent_waiting
            && !shown.notice.is_urgent()
        {
            let earliest = shown.since + P2_PREEMPTED_MIN;
            match shown.deadline {
                Some(deadline) => shown.deadline = Some(deadline.min(earliest.max(now))),
                None => shown.left = shown.left.min(P2_PREEMPTED_MIN),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use klauvie_domain::{Provider, SessionId};

    use super::*;

    fn id(receipt: i64) -> PopupId {
        PopupId::Notification(Receipt::new(receipt).expect("positive receipt"))
    }

    fn notice(receipt: i64, priority: PriorityView) -> PopupNotice {
        PopupNotice {
            id: id(receipt),
            priority,
            kind: if priority == PriorityView::P1 {
                PopupKind::Question
            } else {
                PopupKind::ReadyToReview
            },
            provider: ProviderView::Claude,
            project: Some("klauvie".into()),
            source: PopupSource::Session {
                key: SessionKey {
                    provider: Provider::Claude,
                    session_id: SessionId::new("s1").expect("id"),
                },
                workspace: None,
            },
        }
    }

    fn p1(receipt: i64) -> PopupNotice {
        notice(receipt, PriorityView::P1)
    }
    fn p2(receipt: i64) -> PopupNotice {
        notice(receipt, PriorityView::P2)
    }
    fn shown(director: &PopupDirector) -> Option<i64> {
        director.view()?.id.receipt().map(Receipt::get)
    }
    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn nothing_shows_until_a_live_notice_arrives() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        assert!(!director.tick(start));
        assert!(director.view().is_none());
        assert!(director.is_idle());
        assert_eq!(director.next_wake(start), None);
    }

    #[test]
    fn the_same_receipt_never_shows_twice() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        assert_eq!(director.push(p1(7), start), Pushed::Queued);
        assert_eq!(director.push(p1(7), start), Pushed::Duplicate);
        director.tick(start);
        assert_eq!(shown(&director), Some(7));
        assert!(director.close(id(7), start + secs(1)));
        assert_eq!(director.push(p1(7), start + secs(2)), Pushed::Duplicate);
        director.tick(start + secs(3));
        assert!(director.is_idle());
    }

    #[test]
    fn p1_goes_before_p2_and_each_priority_keeps_its_order() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        // Something is already showing, so the rest queue.
        director.push(p2(1), start);
        director.tick(start);
        for notice in [p2(2), p1(3), p2(4), p1(5)] {
            director.push(notice, start);
        }
        let mut order = vec![shown(&director).unwrap()];
        let mut now = start;
        while !director.is_idle() {
            now += secs(60);
            director.tick(now); // the visible one expires
            now += GAP;
            director.tick(now); // the next one arrives
            order.extend(shown(&director));
        }
        assert_eq!(order, [1, 3, 5, 2, 4]);
    }

    #[test]
    fn the_queue_is_bounded_and_the_overflow_is_counted() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p2(1), start);
        director.tick(start);
        for receipt in 2..(2 + QUEUE_LIMIT as i64) {
            assert_eq!(director.push(p2(receipt), start), Pushed::Queued);
        }
        // A full queue of P2: a ninth waiting P2 evicts the oldest.
        assert_eq!(director.push(p2(100), start), Pushed::Queued);
        assert_eq!(director.receipts().len(), QUEUE_LIMIT + 1);
        let view = director.view().unwrap();
        assert_eq!(
            view.more,
            QUEUE_LIMIT as u32 + 1,
            "waiting plus the evicted one"
        );
        assert!(
            !director.receipts().contains(&2),
            "the oldest P2 was evicted"
        );
        assert!(director.receipts().contains(&100));
    }

    #[test]
    fn a_full_queue_makes_room_for_p1_but_never_for_more_p2() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        for receipt in 2..(2 + QUEUE_LIMIT as i64) {
            director.push(p2(receipt), start);
        }
        assert_eq!(director.push(p1(50), start), Pushed::Queued);
        assert!(director.receipts().contains(&50));
        // Fill with P1 only, then a P2 has no room.
        let mut full = PopupDirector::new();
        full.push(p1(1), start);
        full.tick(start);
        for receipt in 2..(2 + QUEUE_LIMIT as i64) {
            full.push(p1(receipt), start);
        }
        assert_eq!(full.push(p2(60), start), Pushed::Dropped);
        assert!(!full.receipts().contains(&60));
        assert_eq!(full.receipts().len(), QUEUE_LIMIT + 1, "still bounded");
        // A newer P1 replaces the oldest waiting P1.
        assert_eq!(full.push(p1(70), start), Pushed::Queued);
        assert!(full.receipts().contains(&70));
        assert!(!full.receipts().contains(&2));
        assert_eq!(full.receipts().len(), QUEUE_LIMIT + 1);
    }

    #[test]
    fn p1_stays_longer_than_p2() {
        let start = Instant::now();
        let mut urgent = PopupDirector::new();
        urgent.push(p1(1), start);
        urgent.tick(start);
        assert_eq!(urgent.next_wake(start), Some(start + P1_VISIBLE));
        assert!(!urgent.tick(start + P1_VISIBLE - Duration::from_millis(1)));
        assert!(urgent.tick(start + P1_VISIBLE));
        assert!(urgent.view().is_none());

        let mut calm = PopupDirector::new();
        calm.push(p2(1), start);
        calm.tick(start);
        assert_eq!(calm.next_wake(start), Some(start + P2_VISIBLE));
        assert!(calm.tick(start + P2_VISIBLE));
        // The owner's durations: questions and permissions 10 s, the review nudge 8 s.
        assert_eq!(P1_VISIBLE, secs(10));
        assert_eq!(P2_VISIBLE, secs(8));
        assert!(RESUME_MIN <= P2_VISIBLE);
    }

    #[test]
    fn the_next_popup_waits_for_the_gap() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p2(1), start);
        director.push(p2(2), start);
        director.tick(start);
        let gone = start + P2_VISIBLE;
        assert!(director.tick(gone));
        assert_eq!(shown(&director), None);
        assert_eq!(director.next_wake(gone), Some(gone + GAP));
        assert!(!director.tick(gone + GAP - Duration::from_millis(1)));
        assert!(director.tick(gone + GAP));
        assert_eq!(shown(&director), Some(2));
    }

    #[test]
    fn a_waiting_p1_shortens_a_p2_nudge_but_not_below_its_minimum() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p2(1), start);
        director.tick(start);
        let arrival = start + secs(1);
        director.push(p1(2), arrival);
        assert_eq!(
            director.next_wake(arrival),
            Some(start + P2_PREEMPTED_MIN),
            "visible for the minimum, then it makes way"
        );
        // Arriving late in the nudge only ends it as planned.
        let mut late = PopupDirector::new();
        late.push(p2(1), start);
        late.tick(start);
        late.push(p1(2), start + secs(6));
        assert_eq!(late.next_wake(start + secs(6)), Some(start + secs(6)));
        late.tick(start + secs(6));
        assert_eq!(shown(&late), None);
        late.tick(start + secs(6) + GAP);
        assert_eq!(shown(&late), Some(2));
    }

    #[test]
    fn a_visible_p1_is_never_cut_short_by_another_p1() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        director.push(p1(2), start + secs(1));
        assert_eq!(director.next_wake(start), Some(start + P1_VISIBLE));
    }

    #[test]
    fn a_held_popup_pauses_while_the_pointer_is_over_it_and_resumes_when_it_leaves() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p2(1), start);
        director.tick(start);
        let receipt = id(1);
        assert!(director.hold(receipt, true, start + secs(7)));
        // Only the lease can end the pause; the countdown itself no longer ends it.
        assert_eq!(
            director.next_wake(start),
            Some(start + secs(7) + HOLD_LEASE)
        );
        assert!(!director.tick(start + P2_VISIBLE + secs(1)));
        assert_eq!(shown(&director), Some(1));
        // The pointer leaves: what was left (1 s) is raised to the minimum.
        let released = start + secs(9);
        assert!(director.hold(receipt, false, released));
        assert_eq!(director.next_wake(released), Some(released + RESUME_MIN));
        assert!(!director.tick(released + RESUME_MIN - Duration::from_millis(1)));
        assert!(director.tick(released + RESUME_MIN));
        assert_eq!(shown(&director), None);
        // A hold for another receipt changes nothing.
        assert!(!director.hold(id(9), true, released));
    }

    #[test]
    fn a_p1_that_still_has_time_keeps_it_after_the_pointer_leaves() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        let receipt = id(1);
        director.hold(receipt, true, start + secs(2));
        director.hold(receipt, false, start + secs(4));
        // 8 s were left when the hold began and the pause did not use them up.
        assert_eq!(director.next_wake(start), Some(start + secs(4) + secs(8)));
    }

    #[test]
    fn a_lost_pointer_leave_cannot_keep_a_popup_forever() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        let receipt = id(1);
        // The pointer entered at 3 s and "left" was never delivered.
        let entered = start + secs(3);
        assert!(director.hold(receipt, true, entered));
        let lease_end = entered + HOLD_LEASE;
        assert_eq!(director.next_wake(entered), Some(lease_end));
        assert!(!director.tick(lease_end - Duration::from_millis(1)));
        assert_eq!(shown(&director), Some(1));
        // The lease ends by itself: the countdown resumes with what was left (7 s) ...
        director.tick(lease_end);
        assert_eq!(director.next_wake(lease_end), Some(lease_end + secs(7)));
        // ... and the popup closes without any further message.
        assert!(director.tick(lease_end + secs(7)));
        assert_eq!(shown(&director), None);
    }

    #[test]
    fn pointer_movement_renews_the_lease() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        let receipt = id(1);
        director.hold(receipt, true, start + secs(1));
        director.hold(receipt, true, start + secs(10));
        assert_eq!(
            director.next_wake(start),
            Some(start + secs(10) + HOLD_LEASE)
        );
        assert!(!director.tick(start + secs(1) + HOLD_LEASE));
        assert_eq!(shown(&director), Some(1));
    }

    #[test]
    fn a_popup_waits_while_its_session_is_being_shown() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(notice(1, PriorityView::P2), start);
        director.tick(start);
        assert!(director.go(id(1), start + secs(7)).is_some());
        assert_eq!(director.go(id(1), start + secs(7)), None, "one at a time");
        // VS Code takes the focus, so the page reports that the pointer left; a question arrives
        // and the notification is answered elsewhere. None of it hides how this ends.
        director.hold(id(1), false, start + secs(8));
        director.push(p1(2), start + secs(8));
        director.retain_all(|notice| notice.id != id(1), start + secs(20));
        assert_eq!(shown(&director), Some(1));
        // An answer that never comes cannot keep it either.
        let lease_end = start + secs(7) + GO_LEASE;
        assert_eq!(director.next_wake(start + secs(20)), Some(lease_end));
        director.tick(lease_end);
        assert!(director.tick(lease_end + RESUME_MIN));
        assert_eq!(shown(&director), None);
    }

    #[test]
    fn a_popup_stays_readable_after_its_session_was_not_shown() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.tick(start);
        director.go(id(1), start + secs(9)).expect("showing");
        let failed = start + secs(12);
        director.stay(id(1), failed);
        assert_eq!(director.next_wake(failed), Some(failed + REASON_VISIBLE));
        // The pointer works again, and so does another try.
        assert!(director.go(id(1), failed + secs(1)).is_some());
        director.stay(id(9), failed + secs(1));
        assert_eq!(
            director.next_wake(failed),
            Some(failed + secs(1) + GO_LEASE),
            "another popup's end changes nothing"
        );
    }

    #[test]
    fn a_closed_popup_leaves_no_hold_behind() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.push(p1(2), start);
        director.tick(start);
        let receipt = id(1);
        director.hold(receipt, true, start + secs(1));
        assert!(director.close(receipt, start + secs(2)));
        director.tick(start + secs(2) + GAP);
        // The next popup counts down normally; the old hold does not touch it.
        assert_eq!(shown(&director), Some(2));
        assert_eq!(
            director.next_wake(start),
            Some(start + secs(2) + GAP + P1_VISIBLE)
        );
        assert!(!director.hold(receipt, false, start + secs(3)));
    }

    #[test]
    fn suppressing_clears_the_popup_and_the_queue_and_nothing_replays_afterwards() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.push(p2(2), start);
        director.push(p1(3), start);
        director.tick(start);
        assert_eq!(shown(&director), Some(1));
        // The main window opens.
        let opened = start + secs(1);
        assert!(director.suppress(true, opened));
        assert!(director.is_idle());
        assert_eq!(director.next_wake(opened), None);
        // A notification that arrives meanwhile is neither shown nor queued.
        assert!(matches!(
            director.push(p1(4), opened),
            Pushed::InApp(view) if view.id == p1(4).id && view.more == 0
        ));
        assert_eq!(director.push(p1(4), opened), Pushed::Duplicate);
        director.tick(opened + secs(60));
        assert!(director.is_idle());
        // The window goes back to the tray: the old ones stay gone, a new one works again.
        let hidden = opened + secs(120);
        assert!(!director.suppress(false, hidden));
        director.tick(hidden + secs(60));
        assert!(director.is_idle());
        for old in 1..=4 {
            assert_eq!(director.push(p1(old), hidden), Pushed::Duplicate, "{old}");
        }
        assert_eq!(director.push(p1(5), hidden), Pushed::Queued);
        director.tick(hidden + secs(60));
        assert_eq!(shown(&director), Some(5));
    }

    #[test]
    fn suppressing_twice_or_with_nothing_showing_changes_nothing() {
        let mut director = PopupDirector::new();
        let now = Instant::now();
        assert!(!director.suppress(true, now), "nothing was showing");
        assert!(!director.suppress(true, now), "already suppressed");
        assert!(!director.suppress(false, now));
        assert!(!director.suppress(false, now));
    }

    #[test]
    fn closing_shows_the_next_one_after_the_gap_and_never_replays() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.push(p1(2), start);
        director.tick(start);
        assert!(!director.close(id(2), start), "not the visible one");
        assert!(director.close(id(1), start + secs(3)));
        assert_eq!(shown(&director), None);
        director.tick(start + secs(3) + GAP);
        assert_eq!(shown(&director), Some(2));
        assert_eq!(director.push(p1(1), start + secs(5)), Pushed::Duplicate);
    }

    #[test]
    fn a_p1_resolved_before_it_shows_leaves_the_queue_and_the_visible_popup_stays() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.push(p1(2), start);
        director.push(p2(3), start);
        director.tick(start);
        director.retain_waiting(|notice| notice.id != id(2));
        assert_eq!(director.receipts(), [1, 3]);
        assert_eq!(shown(&director), Some(1));
        assert_eq!(director.view().unwrap().more, 1);
    }

    #[test]
    fn a_notification_read_elsewhere_closes_its_popup_and_the_next_follows() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p1(1), start);
        director.push(p1(2), start);
        director.tick(start);
        let now = start + secs(2);
        director.retain_all(|notice| notice.id != id(1), now);
        assert_eq!(shown(&director), None);
        director.tick(now + GAP);
        assert_eq!(shown(&director), Some(2));
    }

    #[test]
    fn the_overflow_count_resets_once_the_queue_is_idle() {
        let mut director = PopupDirector::new();
        let start = Instant::now();
        director.push(p2(1), start);
        director.tick(start);
        for receipt in 2..(2 + QUEUE_LIMIT as i64 + 3) {
            director.push(p2(receipt), start);
        }
        assert!(director.view().unwrap().more > QUEUE_LIMIT as u32);
        let mut now = start;
        while !director.is_idle() {
            now += secs(30);
            director.tick(now);
        }
        director.push(p2(500), now);
        director.tick(now + GAP);
        assert_eq!(director.view().unwrap().more, 0);
    }
}
