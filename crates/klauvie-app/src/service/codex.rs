//! Asking Codex for its plan limits and conversation titles. A reading starts a short process,
//! so it follows Codex activity (see [`super::schedule::Schedule`]).

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use klauvie_domain::Provider;
use klauvie_integrations::{
    CodexRead, CodexReading, MAX_CODEX_TITLES, ProviderReadError, find_codex_program,
};

use super::{
    Actor,
    limits::{FIRST_DELAY, LimitsProblem, Reader, approved},
    titles::{Turns, submit_titles},
};
use crate::trust;

#[derive(Default)]
pub(super) struct Codex {
    pub(super) limits: Reader<CodexReading>,
    turns: Turns,
}

impl Actor {
    pub(super) fn codex_home(&self) -> Option<PathBuf> {
        approved(self.host.as_deref()?.panel_trust_status(), Provider::Codex)
            .map(|status| PathBuf::from(trust::shown_directory(&status.directory)))
    }

    /// After a launch and after every change of an approval.
    pub(super) fn codex_approval_changed(&mut self, delay: bool) {
        if !self.config.read_codex {
            return;
        }
        let limits = &self.codex.limits;
        if self.codex_home().is_none() {
            self.codex = Codex {
                limits: Reader::not_approved(),
                ..Codex::default()
            };
        } else if limits.problem == Some(LimitsProblem::NotApproved) || delay {
            let delay = if delay { FIRST_DELAY } else { Duration::ZERO };
            let limits = &mut self.codex.limits;
            limits.problem = None;
            limits.schedule.propose(Instant::now() + delay);
        }
    }

    /// Called when stored data changed, which every Codex event does.
    pub(super) fn codex_observe(&mut self) {
        if self.config.read_codex {
            let newest = self.newest_activity(Provider::Codex);
            self.codex.limits.observe(newest);
        }
    }

    pub(super) fn codex_start(&mut self) {
        let newest = self.newest_activity(Provider::Codex);
        self.codex.limits.schedule.started(newest);
        let Some(home) = self.codex_home() else {
            self.codex.limits.problem = Some(LimitsProblem::NotApproved);
            return;
        };
        let Some(program) = trust::user_home().and_then(|home| find_codex_program(&home)) else {
            return self.codex.limits.not_installed();
        };
        let sessions = self.titled_sessions(Provider::Codex, MAX_CODEX_TITLES);
        let sessions = self.codex.turns.next(sessions, MAX_CODEX_TITLES);
        match CodexRead::start(&program, &home, sessions) {
            Ok(reading) => self.codex.limits.reading = Some(reading),
            Err(_) => self.codex.limits.failed(),
        }
    }

    pub(super) fn codex_done(&mut self, outcome: Result<CodexReading, ProviderReadError>) {
        self.codex.limits.reading = None;
        let Ok(reading) = outcome else {
            return self.codex.limits.failed();
        };
        let Some(host) = self.host.as_deref() else {
            return;
        };
        submit_titles(host, reading.titles);
        self.codex.limits.take_limits(host, reading.usage);
        // What happened while Codex was answering is not in this reading.
        self.codex_observe();
    }
}
