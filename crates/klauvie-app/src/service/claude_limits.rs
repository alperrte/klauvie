//! Asking the user's Claude account for its plan limits, without a terminal and without a
//! message. Off until the user turns it on, because the answer's shape is experimental. A
//! reading starts a short process, so it follows Claude activity (see
//! [`super::schedule::Schedule`]).

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use klauvie_domain::{Provider, UsageAccount, UsageReport};
use klauvie_integrations::{
    ClaudeRead, NoLimits, PanelTrustStatus, ProviderReadError, find_claude_program,
};

use super::{
    Actor,
    limits::{FIRST_DELAY, LimitsProblem, Reader, approved},
};
use crate::{
    AppError, TrustProblem,
    dto::{TrustView, UsageGap},
    trust,
};

pub(super) type ClaudeLimits = Reader<Result<UsageReport, NoLimits>>;

impl Actor {
    fn claude_approval(&self) -> Option<&PanelTrustStatus> {
        approved(self.host.as_deref()?.panel_trust_status(), Provider::Claude)
    }

    fn reads_claude(&self) -> bool {
        self.config.read_claude_limits
            && self
                .host
                .as_deref()
                .is_some_and(|host| host.reads_claude_limits())
    }

    /// After a launch, an approval that was missing or a change of the user's choice.
    pub(super) fn claude_limits_changed(&mut self, delay: bool) {
        if !self.reads_claude() {
            // Dropping a reading in progress stops it.
            self.claude_limits = ClaudeLimits::default();
        } else if self.claude_approval().is_none() {
            self.claude_limits = ClaudeLimits::not_approved();
        } else {
            let delay = if delay { FIRST_DELAY } else { Duration::ZERO };
            self.claude_limits.problem = None;
            self.claude_limits.schedule.propose(Instant::now() + delay);
        }
    }

    /// Called when stored data changed, which every Claude event does.
    pub(super) fn claude_limits_observe(&mut self) {
        if self.reads_claude() {
            let newest = self.newest_activity(Provider::Claude);
            self.claude_limits.observe(newest);
        }
    }

    pub(super) fn claude_limits_start(&mut self) {
        let newest = self.newest_activity(Provider::Claude);
        self.claude_limits.schedule.started(newest);
        let approval = self.claude_approval().and_then(|status| {
            // The account key a connected status line uses too, so both describe one account.
            let account = UsageAccount::new(status.configuration.as_str())?;
            let folder = PathBuf::from(trust::shown_directory(&status.directory));
            Some((folder, account))
        });
        let Some((folder, account)) = approval else {
            self.claude_limits.problem = Some(LimitsProblem::NotApproved);
            return;
        };
        let home = trust::user_home();
        let program = home.as_deref().and_then(find_claude_program);
        let (Some(home), Some(program)) = (home, program) else {
            return self.claude_limits.not_installed();
        };
        match ClaudeRead::start(&program, &home, &folder, account) {
            Ok(reading) => self.claude_limits.reading = Some(reading),
            Err(_) => self.claude_limits.failed(),
        }
    }

    pub(super) fn claude_limits_done(
        &mut self,
        outcome: Result<Result<UsageReport, NoLimits>, ProviderReadError>,
    ) {
        self.claude_limits.reading = None;
        let Ok(usage) = outcome else {
            return self.claude_limits.failed();
        };
        let Some(host) = self.host.as_deref() else {
            return;
        };
        self.claude_limits.take_limits(host, usage);
        // What happened while the program was answering is not in this reading.
        self.claude_limits_observe();
    }

    /// Why there are no Claude limits. A connected status line is the other source; it reports
    /// only from terminal conversations.
    pub(super) fn claude_gap(&self, known: bool) -> Option<UsageGap> {
        if self.reads_claude() {
            return self.claude_limits.gap(known);
        }
        // Which settings file is connected matters only while there is nothing to show.
        (!known).then(|| {
            if trust::sends_limits(&self.discovered().configurations) {
                UsageGap::WaitingTerminal
            } else {
                UsageGap::NotConnected
            }
        })
    }

    /// Turning it on needs a build that can ask and the approved Claude connection the limits
    /// belong to.
    pub(super) async fn set_claude_limits(
        &mut self,
        enabled: bool,
        deadline: Instant,
    ) -> Result<TrustView, AppError> {
        if enabled && !self.config.read_claude_limits {
            return Err(AppError::Trust {
                reason: TrustProblem::CapabilityNotAllowed,
            });
        }
        if enabled && self.claude_approval().is_none() {
            return Err(AppError::Trust {
                reason: TrustProblem::NotApproved,
            });
        }
        let host = self.host.as_deref_mut().ok_or(self.unavailable)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let stored = tokio::time::timeout(remaining, host.set_claude_limits(enabled)).await;
        // Turned off counts at once, even when it could not be stored.
        self.claude_limits_changed(false);
        stored.map_err(|_| AppError::Timeout)??;
        let discovered = self.discovered();
        self.trust_view(&discovered)
    }

    /// A withdrawn approval takes the permission to ask the account with it, so a later
    /// approval never switches it on again by itself.
    pub(super) async fn claude_approval_revoked(
        &mut self,
        deadline: Instant,
    ) -> Result<(), AppError> {
        let on = self
            .host
            .as_deref()
            .is_some_and(|host| host.reads_claude_limits());
        if on && self.claude_approval().is_none() {
            self.set_claude_limits(false, deadline).await?;
        }
        Ok(())
    }
}
