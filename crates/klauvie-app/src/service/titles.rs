//! The names sessions have in their provider's own list. Codex names come with its limits;
//! Claude names come from an open VS Code window through Klauvie's extension.

use std::time::{Duration, Instant, SystemTime};

use klauvie_domain::{Provider, SessionKey, SessionTitle};
use klauvie_integrations::{ClaudeTitleRead, MAX_CLAUDE_TITLES, ProviderReport, RuntimeHost};

use super::{Actor, schedule::Schedule};
use crate::show_session;

/// A question to a window costs little, but a name hardly ever changes.
const INTERVAL: Duration = Duration::from_secs(2 * 60);

/// The reading in progress and the plan for the next one. No window or no answer is nothing to
/// report: the session keeps its number, and the next activity asks again.
pub(super) struct ClaudeTitles {
    schedule: Schedule,
    turns: Turns,
    reading: Option<ClaudeTitleRead>,
}

impl Default for ClaudeTitles {
    fn default() -> Self {
        Self {
            schedule: Schedule::new(INTERVAL),
            turns: Turns::default(),
            reading: None,
        }
    }
}

impl ClaudeTitles {
    /// None while nothing is planned or a reading is in progress.
    pub(super) fn wake(&self) -> Option<tokio::time::Instant> {
        if self.reading.is_some() {
            return None;
        }
        self.schedule.due().map(tokio::time::Instant::from_std)
    }

    /// Waits forever while there is no reading.
    pub(super) async fn finished(&mut self) -> Vec<(SessionKey, SessionTitle)> {
        match self.reading.as_mut() {
            Some(reading) => reading.finished().await,
            None => std::future::pending().await,
        }
    }
}

pub(super) fn submit_titles(host: &RuntimeHost, titles: Vec<(SessionKey, SessionTitle)>) {
    if titles.is_empty() {
        return;
    }
    // Titles that find no room are asked for again with a later reading.
    let _ = host.submit_report(ProviderReport {
        titles,
        usage: None,
    });
}

/// Which sessions a reading asks for when there are more than it can take. Each reading goes on
/// where the last one ended, so no session waits forever behind others that have no name.
#[derive(Default)]
pub(super) struct Turns {
    next: usize,
}

impl Turns {
    pub(super) fn next(&mut self, mut sessions: Vec<SessionKey>, limit: usize) -> Vec<SessionKey> {
        if sessions.len() <= limit {
            self.next = 0;
            return sessions;
        }
        let start = self.next % sessions.len();
        sessions.rotate_left(start);
        self.next = (start + limit) % sessions.len();
        sessions.truncate(limit);
        sessions
    }
}

impl Actor {
    pub(super) fn newest_activity(&self, provider: Provider) -> Option<SystemTime> {
        let sessions = self.host.as_deref()?.recent_sessions(provider, 1);
        sessions.first().map(|(_, seen)| *seen)
    }

    /// The sessions worth a title: those the user has in view, in the order they are shown, and
    /// then the `limit` most recent ones.
    pub(super) fn titled_sessions(&self, provider: Provider, limit: usize) -> Vec<SessionKey> {
        let drawer = self.drawer.iter().map(|drawer| &drawer.session);
        let mut sessions: Vec<SessionKey> = Vec::new();
        for key in drawer.chain(&self.in_view) {
            if key.provider == provider && !sessions.contains(key) {
                sessions.push(key.clone());
            }
        }
        if let Some(host) = self.host.as_deref() {
            for (key, _) in host.recent_sessions(provider, limit) {
                if !sessions.contains(&key) {
                    sessions.push(key);
                }
            }
        }
        sessions
    }

    /// Called when stored data changed, which every Claude event does.
    pub(super) fn claude_titles_observe(&mut self) {
        if self.config.read_claude_titles && self.claude_titles.reading.is_none() {
            let newest = self.newest_activity(Provider::Claude);
            self.claude_titles.schedule.observe(newest, Instant::now());
        }
    }

    pub(super) fn claude_titles_start(&mut self) {
        let newest = self.newest_activity(Provider::Claude);
        self.claude_titles.schedule.started(newest);
        self.claude_titles.schedule.succeeded(Instant::now());
        let sessions = self.titled_sessions(Provider::Claude, MAX_CLAUDE_TITLES);
        let sessions = self.claude_titles.turns.next(sessions, MAX_CLAUDE_TITLES);
        if sessions.is_empty() {
            return;
        }
        self.claude_titles.reading = show_session::bridge()
            .and_then(|bridge| ClaudeTitleRead::start(bridge, sessions))
            .ok();
    }

    pub(super) fn claude_titles_done(&mut self, titles: Vec<(SessionKey, SessionTitle)>) {
        self.claude_titles.reading = None;
        if let Some(host) = self.host.as_deref() {
            submit_titles(host, titles);
        }
        // What happened while the window was answering is not in this reading.
        self.claude_titles_observe();
    }
}

#[cfg(test)]
mod tests {
    use klauvie_domain::SessionId;

    use super::*;

    fn sessions(numbers: std::ops::Range<usize>) -> Vec<SessionKey> {
        numbers
            .map(|number| SessionKey {
                provider: Provider::Claude,
                session_id: SessionId::new(&format!("session-{number}")).unwrap(),
            })
            .collect()
    }

    #[test]
    fn a_short_list_is_read_whole_every_time() {
        let mut turns = Turns::default();
        for _ in 0..3 {
            assert_eq!(turns.next(sessions(0..24), 24), sessions(0..24));
        }
    }

    #[test]
    fn a_long_list_starts_with_what_is_shown_first_and_leaves_nobody_out() {
        let mut turns = Turns::default();
        assert_eq!(turns.next(sessions(0..30), 24), sessions(0..24));
        let mut second = sessions(24..30);
        second.extend(sessions(0..18));
        assert_eq!(turns.next(sessions(0..30), 24), second);
    }

    #[test]
    fn a_list_that_shrank_is_still_read_within_its_bounds() {
        let mut turns = Turns::default();
        turns.next(sessions(0..100), 24);
        turns.next(sessions(0..100), 24);
        assert_eq!(turns.next(sessions(0..25), 24).len(), 24);
        assert_eq!(turns.next(sessions(0..3), 24), sessions(0..3));
        assert!(turns.next(Vec::new(), 24).is_empty());
    }
}
