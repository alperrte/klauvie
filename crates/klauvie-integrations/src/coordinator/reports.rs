use std::{collections::VecDeque, time::Duration};

use klauvie_domain::{SessionKey, UsageReport};
use klauvie_storage::{RaisedUsageNotice, Storage};

use super::{PipelineError, ProviderReport, Shared, StorageHealth};

const REPORT_CAPACITY: usize = 16;
const NOTICE_CAPACITY: usize = 16;
/// Sessions repeat the same limits with every reply. An unchanged reading is written again only
/// after this long, which keeps "last updated" honest without a write per reply.
const UNCHANGED_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Reports {
    waiting: VecDeque<ProviderReport>,
    /// The last stored reading of each recently seen account, newest last.
    stored: VecDeque<UsageReport>,
    notices: VecDeque<RaisedUsageNotice>,
}

impl Reports {
    /// False when the queue is full.
    pub fn push(&mut self, report: ProviderReport) -> bool {
        let same = |other: &&mut ProviderReport| {
            let account = |report: &ProviderReport| {
                report
                    .usage
                    .as_ref()
                    .map(|usage| (usage.provider, usage.account.clone()))
            };
            let sessions = |report: &ProviderReport| -> Vec<SessionKey> {
                report.titles.iter().map(|(key, _)| key.clone()).collect()
            };
            sessions(other) == sessions(&report) && account(other) == account(&report)
        };
        if let Some(waiting) = self.waiting.iter_mut().find(same) {
            *waiting = report;
            return true;
        }
        if self.waiting.len() == REPORT_CAPACITY {
            return false;
        }
        self.waiting.push_back(report);
        true
    }

    /// The next report with something to write.
    pub fn take(&mut self) -> Option<ProviderReport> {
        while let Some(mut report) = self.waiting.pop_front() {
            report.usage = report.usage.filter(|usage| !self.repeats(usage));
            if !report.titles.is_empty() || report.usage.is_some() {
                return Some(report);
            }
        }
        None
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    pub fn next_notice(&mut self) -> Option<RaisedUsageNotice> {
        self.notices.pop_front()
    }

    fn repeats(&self, usage: &UsageReport) -> bool {
        self.stored.iter().any(|known| {
            known.provider == usage.provider
                && known.account == usage.account
                && known.source == usage.source
                && known.windows() == usage.windows()
                // A clock set back is not a repeat.
                && usage
                    .read_at
                    .duration_since(known.read_at)
                    .is_ok_and(|age| age < UNCHANGED_INTERVAL)
        })
    }

    fn remember(&mut self, usage: UsageReport) {
        self.stored
            .retain(|known| known.provider != usage.provider || known.account != usage.account);
        if self.stored.len() == klauvie_storage::MAX_USAGE_ACCOUNTS {
            self.stored.pop_front();
        }
        self.stored.push_back(usage);
    }
}

pub(super) fn store(shared: &Shared, storage: &mut Storage, report: ProviderReport) {
    let result = storage.transaction(|tx| {
        let mut titled = false;
        for (session, title) in &report.titles {
            titled |= tx.set_session_title(session, Some(title))?;
        }
        let raised = match &report.usage {
            Some(usage) => tx.record_usage(usage)?,
            None => None,
        };
        Ok((titled, raised))
    });
    let mut state = shared.lock();
    match result {
        Ok((titled, raised)) => {
            state.status.storage_health = StorageHealth::Healthy;
            if let Some(usage) = report.usage {
                state.reports.remember(usage);
            }
            let changed = titled || raised.is_some();
            for notice in raised.into_iter().flatten() {
                // The oldest makes room: the newest level is the one that matters.
                if state.reports.notices.len() == NOTICE_CAPACITY {
                    state.reports.notices.pop_front();
                }
                state.reports.notices.push_back(notice);
            }
            if changed {
                shared.publish_revision();
            }
        }
        Err(error) => {
            state.record_storage_error(&error);
            state.status.last_error = Some(PipelineError::Storage(error));
        }
    }
}
