//! Progress of the first setup. The rules are in `klauvie-domain`; this only asks storage.

use std::time::{Instant, SystemTime};

use klauvie_domain::{Onboarding, OnboardingAction, OnboardingStatus, OnboardingStep};
use klauvie_integrations::{MaintenanceAction, MaintenanceResult};

use super::{Actor, until_deadline};
use crate::{
    AppError,
    dto::{OnboardingChange, OnboardingStatusView, OnboardingStepView, OnboardingView},
};

impl Actor {
    pub(super) async fn onboarding(
        &mut self,
        deadline: Instant,
    ) -> Result<OnboardingView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        match until_deadline(deadline, || {
            host.maintenance(MaintenanceAction::ReadOnboarding)
        })
        .await?
        {
            MaintenanceResult::Onboarding(progress) => {
                Ok(view(&progress, self.onboarding_continued))
            }
            _ => Err(AppError::Internal),
        }
    }

    pub(super) async fn change_onboarding(
        &mut self,
        change: OnboardingChange,
        deadline: Instant,
    ) -> Result<OnboardingView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let change = MaintenanceAction::ChangeOnboarding {
            action: action(change),
            // The time comes from this process, never from the UI.
            at: SystemTime::now(),
        };
        match until_deadline(deadline, || host.maintenance(change.clone())).await? {
            MaintenanceResult::OnboardingChanged(Ok(progress)) => {
                self.onboarding_continued = true;
                Ok(view(&progress, true))
            }
            MaintenanceResult::OnboardingChanged(Err(_)) => Err(AppError::OnboardingMoved),
            _ => Err(AppError::Internal),
        }
    }
}

/// `continued`: the setup was opened or changed in this run of Klauvie.
fn view(progress: &Onboarding, continued: bool) -> OnboardingView {
    OnboardingView {
        status: match progress.status {
            OnboardingStatus::NotStarted => OnboardingStatusView::NotStarted,
            OnboardingStatus::InProgress if continued => OnboardingStatusView::InProgress,
            OnboardingStatus::InProgress => OnboardingStatusView::Interrupted,
            OnboardingStatus::Completed => OnboardingStatusView::Completed,
            OnboardingStatus::Skipped => OnboardingStatusView::Skipped,
            OnboardingStatus::NotRequired => OnboardingStatusView::NotRequired,
        },
        step: step_view(progress.step),
        skipped: progress.skipped.iter().map(step_view).collect(),
        newer_available: progress.newer_flow_available(),
    }
}

fn action(change: OnboardingChange) -> OnboardingAction {
    match change {
        OnboardingChange::Start {} => OnboardingAction::Start,
        OnboardingChange::Advance { from } => OnboardingAction::Advance { from: step(from) },
        OnboardingChange::SkipStep { from } => OnboardingAction::SkipStep { from: step(from) },
        OnboardingChange::SkipAll {} => OnboardingAction::SkipAll,
        OnboardingChange::Complete {} => OnboardingAction::Complete,
        OnboardingChange::Restart {} => OnboardingAction::Restart,
    }
}

fn step(view: OnboardingStepView) -> OnboardingStep {
    match view {
        OnboardingStepView::Welcome => OnboardingStep::Welcome,
        OnboardingStepView::Preferences => OnboardingStep::Preferences,
        OnboardingStepView::Providers => OnboardingStep::Providers,
        OnboardingStepView::Connections => OnboardingStep::Connections,
        OnboardingStepView::ProviderApproval => OnboardingStep::ProviderApproval,
        OnboardingStepView::Verification => OnboardingStep::Verification,
        OnboardingStepView::Celebration => OnboardingStep::Celebration,
    }
}

fn step_view(step: OnboardingStep) -> OnboardingStepView {
    match step {
        OnboardingStep::Welcome => OnboardingStepView::Welcome,
        OnboardingStep::Preferences => OnboardingStepView::Preferences,
        OnboardingStep::Providers => OnboardingStepView::Providers,
        OnboardingStep::Connections => OnboardingStepView::Connections,
        OnboardingStep::ProviderApproval => OnboardingStepView::ProviderApproval,
        OnboardingStep::Verification => OnboardingStepView::Verification,
        OnboardingStep::Celebration => OnboardingStepView::Celebration,
    }
}
