//! Conversions of stored plan limits to the UI contract.

use klauvie_domain::{Provider, UsageLevel, UsageNotice, UsageWindow};
use klauvie_integrations::{UnixMillis, UsageOverview};
use klauvie_storage::{RaisedUsageNotice, UsageRecord};

use crate::{
    AppError,
    dto::{
        AccountUsageView, LimitKind, LimitNoticeView, Millis, ProviderUsageView, Revision,
        UsageGap, UsageView, UsageWindowView,
    },
    mapping::provider_view,
};

/// `gap` is asked once per provider, with whether that provider has any limits stored.
pub fn view(
    revision: Revision,
    overview: &UsageOverview,
    mut gap: impl FnMut(Provider, bool) -> Option<UsageGap>,
) -> Result<UsageView, AppError> {
    let providers = [Provider::Claude, Provider::Codex]
        .into_iter()
        .map(|provider| {
            let accounts = overview
                .accounts
                .iter()
                .filter(|record| record.provider == provider)
                .map(account)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ProviderUsageView {
                provider: provider_view(provider),
                gap: gap(provider, !accounts.is_empty()),
                accounts,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(UsageView {
        revision,
        notices: overview.notices,
        providers,
    })
}

fn account(record: &UsageRecord) -> Result<AccountUsageView, AppError> {
    Ok(AccountUsageView {
        number: record.ordinal,
        read_at: millis(record.read_at)?,
        windows: record
            .windows
            .iter()
            .map(|stored| {
                Ok(UsageWindowView {
                    period_minutes: stored.window.period.minutes(),
                    used: stored.window.used.hundredths(),
                    resets_at: resets_at(&stored.window)?,
                    read_at: millis(stored.read_at)?,
                })
            })
            .collect::<Result<Vec<_>, AppError>>()?,
    })
}

/// `several`: the provider has more than one account, so the notice says which one.
pub fn notice(raised: &RaisedUsageNotice, several: bool) -> Result<LimitNoticeView, AppError> {
    Ok(LimitNoticeView {
        kind: match raised.notice {
            UsageNotice::Reached(UsageLevel::Exhausted) => LimitKind::LimitReached,
            UsageNotice::Reached(UsageLevel::SeventyFive | UsageLevel::Ninety) => {
                LimitKind::LimitWarning
            }
            UsageNotice::Renewed => LimitKind::LimitRenewed,
        },
        provider: provider_view(raised.provider),
        account: several.then_some(raised.ordinal),
        period_minutes: raised.window.period.minutes(),
        used: raised.window.used.hundredths(),
        resets_at: resets_at(&raised.window)?,
    })
}

fn resets_at(window: &UsageWindow) -> Result<Option<Millis>, AppError> {
    window.resets_at.map(millis).transpose()
}

fn millis(time: std::time::SystemTime) -> Result<Millis, AppError> {
    Millis::new(UnixMillis::try_from(time)?.0)
}
