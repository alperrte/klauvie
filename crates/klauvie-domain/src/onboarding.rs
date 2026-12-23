//! Progress of the first setup. It only says how far the user came: a finished step proves
//! nothing about a hook, an approval or a connection.

use std::time::SystemTime;

/// The setup flow this build knows. Raise it when the steps change in a way worth showing again.
pub const ONBOARDING_FLOW: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    /// Vie says hello; the language is chosen.
    Welcome,
    /// Nickname, personality and voice.
    Preferences,
    /// What is installed on this computer.
    Providers,
    /// The chosen connections are set up.
    Connections,
    /// The provider's own approval of the hooks, such as the review in Codex.
    ProviderApproval,
    /// The first real activity, followed by the approval in Klauvie.
    Verification,
    Celebration,
}

impl OnboardingStep {
    pub const ALL: [Self; 7] = [
        Self::Welcome,
        Self::Preferences,
        Self::Providers,
        Self::Connections,
        Self::ProviderApproval,
        Self::Verification,
        Self::Celebration,
    ];
    const FIRST: Self = Self::Welcome;

    fn next(self) -> Option<Self> {
        Self::ALL.get(self as usize + 1).copied()
    }
}

/// A set of steps, in flow order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnboardingSteps(u8);

impl OnboardingSteps {
    pub fn contains(self, step: OnboardingStep) -> bool {
        self.0 & Self::bit(step) != 0
    }

    pub fn iter(self) -> impl Iterator<Item = OnboardingStep> {
        OnboardingStep::ALL
            .into_iter()
            .filter(move |step| self.contains(*step))
    }

    const fn bit(step: OnboardingStep) -> u8 {
        1 << step as u8
    }
}

impl FromIterator<OnboardingStep> for OnboardingSteps {
    fn from_iter<T: IntoIterator<Item = OnboardingStep>>(steps: T) -> Self {
        Self(
            steps
                .into_iter()
                .fold(0, |bits, step| bits | Self::bit(step)),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStatus {
    /// A new installation that has not opened the setup yet.
    NotStarted,
    InProgress,
    Completed,
    Skipped,
    /// Klauvie was in use before the setup existed. It never opens by itself.
    NotRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingAction {
    /// Opens the setup, or continues one that was left unfinished without changing it.
    Start,
    /// Finishes `from`. A repeated or late request names another step and is rejected.
    Advance { from: OnboardingStep },
    /// Leaves `from` for later and goes on.
    SkipStep { from: OnboardingStep },
    /// Leaves the whole setup. What was done so far stays done.
    SkipAll,
    /// Finishes the last step and with it the setup.
    Complete,
    /// The only action that forgets progress. It touches nothing else.
    Restart,
}

/// The action does not fit the stored progress. Nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidOnboardingAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Onboarding {
    pub status: OnboardingStatus,
    /// Where the setup is, or where it was when it ended.
    pub step: OnboardingStep,
    pub skipped: OnboardingSteps,
    /// The flow this progress belongs to.
    pub flow: u32,
    pub started_at: Option<SystemTime>,
    pub finished_at: Option<SystemTime>,
}

impl Onboarding {
    /// Whether this build has a newer flow than the one that ended. Offered, never opened.
    pub fn newer_flow_available(&self) -> bool {
        let ended = match self.status {
            OnboardingStatus::Completed
            | OnboardingStatus::Skipped
            | OnboardingStatus::NotRequired => true,
            OnboardingStatus::NotStarted | OnboardingStatus::InProgress => false,
        };
        ended && self.flow < ONBOARDING_FLOW
    }

    pub fn apply(
        &self,
        action: OnboardingAction,
        at: SystemTime,
    ) -> Result<Self, InvalidOnboardingAction> {
        use OnboardingStatus::{Completed, InProgress, NotRequired, NotStarted, Skipped};

        match (action, self.status) {
            (OnboardingAction::Start, NotStarted)
            | (OnboardingAction::Restart, InProgress | Completed | Skipped | NotRequired) => {
                Ok(Self {
                    status: InProgress,
                    step: OnboardingStep::FIRST,
                    skipped: OnboardingSteps::default(),
                    flow: ONBOARDING_FLOW,
                    started_at: Some(at),
                    finished_at: None,
                })
            }
            (OnboardingAction::Start, InProgress) => Ok(self.clone()),
            (OnboardingAction::Advance { from }, InProgress) => self.leave(from),
            (OnboardingAction::SkipStep { from }, InProgress) => {
                let mut next = self.leave(from)?;
                next.skipped = self.skipped.iter().chain([from]).collect();
                Ok(next)
            }
            (OnboardingAction::SkipAll, NotStarted | InProgress) => Ok(self.end(Skipped, at)),
            (OnboardingAction::Complete, InProgress) if self.step.next().is_none() => {
                Ok(self.end(Completed, at))
            }
            _ => Err(InvalidOnboardingAction),
        }
    }

    fn leave(&self, from: OnboardingStep) -> Result<Self, InvalidOnboardingAction> {
        let step = from
            .next()
            .filter(|_| from == self.step)
            .ok_or(InvalidOnboardingAction)?;
        Ok(Self {
            step,
            flow: ONBOARDING_FLOW,
            ..self.clone()
        })
    }

    fn end(&self, status: OnboardingStatus, at: SystemTime) -> Self {
        Self {
            status,
            flow: ONBOARDING_FLOW,
            finished_at: Some(at),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    const NOW: SystemTime = UNIX_EPOCH;

    fn progress(status: OnboardingStatus, step: OnboardingStep) -> Onboarding {
        Onboarding {
            status,
            step,
            skipped: OnboardingSteps::default(),
            flow: ONBOARDING_FLOW,
            started_at: None,
            finished_at: None,
        }
    }

    fn run(start: Onboarding, actions: &[OnboardingAction]) -> Onboarding {
        actions.iter().fold(start, |state, action| {
            state.apply(*action, NOW).expect("a valid action")
        })
    }

    #[test]
    fn the_whole_flow_can_be_walked_and_steps_skipped() {
        let mut state = run(
            progress(OnboardingStatus::NotStarted, OnboardingStep::Welcome),
            &[OnboardingAction::Start],
        );
        for step in OnboardingStep::ALL {
            assert_eq!(state.step, step);
            let action = match step {
                OnboardingStep::Celebration => OnboardingAction::Complete,
                OnboardingStep::Preferences | OnboardingStep::Verification => {
                    OnboardingAction::SkipStep { from: step }
                }
                _ => OnboardingAction::Advance { from: step },
            };
            state = run(state, &[action]);
        }
        assert_eq!(state.status, OnboardingStatus::Completed);
        assert_eq!(state.finished_at, Some(NOW));
        assert_eq!(
            state.skipped.iter().collect::<Vec<_>>(),
            [OnboardingStep::Preferences, OnboardingStep::Verification]
        );
    }

    #[test]
    fn every_action_that_does_not_fit_the_status_is_rejected() {
        use OnboardingStatus::*;
        let first = OnboardingStep::Welcome;
        let last = OnboardingStep::Celebration;
        let actions = [
            (OnboardingAction::Start, vec![NotStarted, InProgress]),
            (OnboardingAction::Advance { from: first }, vec![InProgress]),
            (OnboardingAction::SkipStep { from: first }, vec![InProgress]),
            (OnboardingAction::SkipAll, vec![NotStarted, InProgress]),
            // Never from the first step, whatever the status.
            (OnboardingAction::Complete, vec![]),
            (
                OnboardingAction::Restart,
                vec![InProgress, Completed, Skipped, NotRequired],
            ),
        ];
        for (action, allowed) in actions {
            for status in [NotStarted, InProgress, Completed, Skipped, NotRequired] {
                assert_eq!(
                    progress(status, first).apply(action, NOW).is_ok(),
                    allowed.contains(&status),
                    "{action:?} from {status:?}"
                );
            }
        }
        // Out of order, repeated, and past the end.
        let third = progress(InProgress, OnboardingStep::Providers);
        for from in [first, OnboardingStep::Preferences, last] {
            for action in [
                OnboardingAction::Advance { from },
                OnboardingAction::SkipStep { from },
            ] {
                assert!(third.apply(action, NOW).is_err(), "{action:?}");
            }
        }
        let end = progress(InProgress, last);
        assert!(
            end.apply(OnboardingAction::Advance { from: last }, NOW)
                .is_err()
        );
        assert!(end.apply(OnboardingAction::Complete, NOW).is_ok());
    }

    #[test]
    fn only_restart_forgets_progress() {
        let later = NOW + Duration::from_secs(60);
        let state = run(
            progress(OnboardingStatus::NotStarted, OnboardingStep::Welcome),
            &[
                OnboardingAction::Start,
                OnboardingAction::SkipStep {
                    from: OnboardingStep::Welcome,
                },
            ],
        );
        assert_eq!(
            state.apply(OnboardingAction::Start, later),
            Ok(state.clone())
        );
        let left = state.apply(OnboardingAction::SkipAll, later).unwrap();
        assert_eq!((left.step, left.skipped), (state.step, state.skipped));
        assert_eq!(left.started_at, Some(NOW));

        let again = left.apply(OnboardingAction::Restart, later).unwrap();
        assert_eq!(again.step, OnboardingStep::Welcome);
        assert_eq!(again.skipped, OnboardingSteps::default());
        assert_eq!((again.started_at, again.finished_at), (Some(later), None));
    }

    #[test]
    fn a_newer_flow_is_offered_only_after_an_older_one_ended() {
        for (status, offered) in [
            (OnboardingStatus::NotStarted, false),
            (OnboardingStatus::InProgress, false),
            (OnboardingStatus::Completed, true),
            (OnboardingStatus::Skipped, true),
            (OnboardingStatus::NotRequired, true),
        ] {
            let current = progress(status, OnboardingStep::Welcome);
            assert!(!current.newer_flow_available());
            let older = Onboarding {
                flow: ONBOARDING_FLOW - 1,
                ..current
            };
            assert_eq!(older.newer_flow_available(), offered, "{status:?}");
        }
    }
}
