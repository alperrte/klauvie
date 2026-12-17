//! Notification centre conversions: UI query to storage filter and storage page to UI view.
//! Pure functions. Every UI value is validated here before storage sees it.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use klauvie_core::NotificationKind;
use klauvie_domain::{AttentionKind, WorkspaceId};
use klauvie_integrations::CenterSnapshot;
use klauvie_storage::{
    CenterFilter, CenterSearch, DismissalFilter, HistoryFilter, MAX_CENTER_PROJECTS,
    NotificationHistoryFilter, ProjectCount, ReadFilter, StatusCounts,
};

use crate::{
    AppError, InputField,
    dto::{
        CenterCounts, CenterFilterInput, CenterItem, CenterKind, CenterProject, CenterStatus,
        CenterView, MAX_SAFE_INTEGER, MAX_SEARCH, Receipt, Revision,
    },
    mapping::{self, count},
    project_name::project_name,
};

/// Projects of the whole history, merged by display name: two workspaces whose last folder is
/// `app` are one project to the user. Names come from untrusted workspace values.
#[derive(Debug, Default)]
pub struct Projects {
    groups: Vec<Group>,
}

#[derive(Debug)]
struct Group {
    name: String,
    workspaces: Vec<WorkspaceId>,
    notifications: u64,
}

impl Projects {
    /// `counts` arrive newest first; the groups keep that order.
    pub fn new(counts: Vec<ProjectCount>) -> Self {
        let mut groups: Vec<Group> = Vec::new();
        for entry in counts {
            let Some(name) = project_name(entry.workspace.as_str()) else {
                continue;
            };
            match groups.iter_mut().find(|group| group.name == name) {
                Some(group) => {
                    group.workspaces.push(entry.workspace);
                    group.notifications += entry.notifications;
                }
                None => groups.push(Group {
                    name,
                    workspaces: vec![entry.workspace],
                    notifications: entry.notifications,
                }),
            }
        }
        Self { groups }
    }

    pub fn views(&self) -> Vec<CenterProject> {
        self.groups
            .iter()
            .map(|group| CenterProject {
                name: group.name.clone(),
                count: count(group.notifications),
            })
            .collect()
    }

    fn named(&self, name: &str) -> Vec<WorkspaceId> {
        self.groups
            .iter()
            .filter(|group| group.name == name)
            .flat_map(|group| group.workspaces.iter().cloned())
            .take(MAX_CENTER_PROJECTS)
            .collect()
    }

    /// Workspaces whose project name contains the text, ignoring case.
    fn containing(&self, text: &str) -> Vec<WorkspaceId> {
        let text = text.to_lowercase();
        self.groups
            .iter()
            .filter(|group| group.name.to_lowercase().contains(&text))
            .flat_map(|group| group.workspaces.iter().cloned())
            .take(MAX_CENTER_PROJECTS)
            .collect()
    }
}

fn invalid(field: InputField) -> AppError {
    AppError::InvalidInput { field }
}

fn time(millis: i64) -> Result<SystemTime, AppError> {
    let millis = u64::try_from(millis).map_err(|_| invalid(InputField::Range))?;
    if i64::try_from(millis).map_or(true, |value| value > MAX_SAFE_INTEGER) {
        return Err(invalid(InputField::Range));
    }
    Ok(UNIX_EPOCH + Duration::from_millis(millis))
}

fn kind(kind: CenterKind) -> NotificationKind {
    match kind {
        CenterKind::Question => NotificationKind::NeedsAttention(AttentionKind::Question),
        CenterKind::Permission => NotificationKind::NeedsAttention(AttentionKind::Permission),
        CenterKind::OtherAttention => NotificationKind::NeedsAttention(AttentionKind::Other),
        CenterKind::ReadyToReview => NotificationKind::ReadyToReview,
    }
}

fn status(status: CenterStatus) -> (ReadFilter, DismissalFilter) {
    match status {
        CenterStatus::All => (ReadFilter::All, DismissalFilter::All),
        CenterStatus::Unread => (ReadFilter::Unread, DismissalFilter::Active),
        CenterStatus::Read => (ReadFilter::Read, DismissalFilter::Active),
        CenterStatus::Dismissed => (ReadFilter::All, DismissalFilter::Dismissed),
        CenterStatus::Earlier => (ReadFilter::ReadOrDismissed, DismissalFilter::All),
    }
}

/// Validates the UI filter and resolves project names to workspaces. `through` bounds the
/// read or change to receipts the UI has seen.
pub fn filter(
    input: &CenterFilterInput,
    projects: &Projects,
    through: Option<Receipt>,
) -> Result<CenterFilter, AppError> {
    let since = input.since.map(time).transpose()?;
    let until = input.until.map(time).transpose()?;
    if let (Some(since), Some(until)) = (since, until)
        && since >= until
    {
        return Err(invalid(InputField::Range));
    }
    let search = match input.search.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(text) => {
            if text.chars().count() > MAX_SEARCH || text.chars().any(char::is_control) {
                return Err(invalid(InputField::Query));
            }
            Some(CenterSearch {
                text: text.to_owned(),
                projects: projects.containing(text),
            })
        }
    };
    let workspaces = match input.project.as_deref() {
        None => None,
        Some(name) if name.is_empty() || name.len() > 512 => {
            return Err(invalid(InputField::Query));
        }
        Some(name) => Some(projects.named(name)),
    };
    let (read, dismissal) = status(input.status);
    Ok(CenterFilter {
        filter: NotificationHistoryFilter {
            history: HistoryFilter {
                provider: mapping::provider(input.provider),
                workspace: None,
                since,
                until,
            },
            kind: input.kind.map(kind),
            priority: None,
            read,
            dismissal,
        },
        workspaces,
        search,
        through: through.map(Receipt::get),
    })
}

fn counts(counts: StatusCounts) -> CenterCounts {
    CenterCounts {
        unread: count(counts.unread),
        read: count(counts.read),
        dismissed: count(counts.dismissed),
    }
}

pub fn view(
    revision: Revision,
    snapshot: CenterSnapshot,
    projects: &Projects,
    can_grow: bool,
) -> Result<CenterView, AppError> {
    let items = snapshot
        .entries
        .into_iter()
        .map(|entry| {
            let project_name = entry
                .workspace
                .as_ref()
                .and_then(|workspace| project_name(workspace.as_str()));
            Ok(CenterItem {
                notification: mapping::notification_item(entry.notification)?,
                project_name,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(CenterView {
        revision,
        items,
        total: count(snapshot.total),
        more: snapshot.more,
        can_grow,
        // Storage reports 0 while the history is empty.
        through: Receipt::new(snapshot.through).ok(),
        counts: counts(snapshot.counts),
        totals: counts(snapshot.totals),
        projects: projects.views(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(entries: &[(&str, u64)]) -> Projects {
        Projects::new(
            entries
                .iter()
                .map(|(workspace, notifications)| ProjectCount {
                    workspace: WorkspaceId::new(workspace).unwrap(),
                    notifications: *notifications,
                })
                .collect(),
        )
    }

    #[test]
    fn workspaces_with_one_project_name_merge_in_newest_first_order() {
        let projects = counts(&[
            (r"C:\work\app", 3),
            (r"C:\work\Api", 2),
            (r"D:\other\app", 4),
            ("/", 9),
        ]);
        let views = projects.views();
        assert_eq!(
            views,
            vec![
                CenterProject {
                    name: "app".into(),
                    count: 7
                },
                CenterProject {
                    name: "Api".into(),
                    count: 2
                },
            ]
        );
        assert_eq!(projects.named("app").len(), 2);
        assert!(projects.named("missing").is_empty());
        assert_eq!(projects.containing("AP").len(), 3);
    }

    #[test]
    fn invalid_input_is_rejected_with_the_field_that_failed() {
        let projects = Projects::default();
        let check = |input: CenterFilterInput| filter(&input, &projects, None).unwrap_err();
        assert_eq!(
            check(CenterFilterInput {
                since: Some(-1),
                ..Default::default()
            }),
            invalid(InputField::Range)
        );
        assert_eq!(
            check(CenterFilterInput {
                since: Some(10),
                until: Some(10),
                ..Default::default()
            }),
            invalid(InputField::Range)
        );
        assert_eq!(
            check(CenterFilterInput {
                search: Some("x".repeat(65)),
                ..Default::default()
            }),
            invalid(InputField::Query)
        );
        assert_eq!(
            check(CenterFilterInput {
                search: Some("a\u{0}b".into()),
                ..Default::default()
            }),
            invalid(InputField::Query)
        );
        assert_eq!(
            check(CenterFilterInput {
                project: Some(String::new()),
                ..Default::default()
            }),
            invalid(InputField::Query)
        );
    }

    #[test]
    fn blank_search_is_no_search_and_status_maps_to_independent_filters() {
        let projects = Projects::default();
        let built = filter(
            &CenterFilterInput {
                search: Some("   ".into()),
                status: CenterStatus::Dismissed,
                ..Default::default()
            },
            &projects,
            None,
        )
        .unwrap();
        assert!(built.search.is_none());
        assert_eq!(built.filter.dismissal, DismissalFilter::Dismissed);
        assert_eq!(built.filter.read, ReadFilter::All);
        assert!(built.workspaces.is_none());

        let earlier = filter(
            &CenterFilterInput {
                status: CenterStatus::Earlier,
                ..Default::default()
            },
            &projects,
            None,
        )
        .unwrap();
        assert_eq!(earlier.filter.read, ReadFilter::ReadOrDismissed);
        assert_eq!(earlier.filter.dismissal, DismissalFilter::All);
    }

    #[test]
    fn an_unknown_project_matches_nothing_instead_of_everything() {
        let built = filter(
            &CenterFilterInput {
                project: Some("gone".into()),
                ..Default::default()
            },
            &Projects::default(),
            None,
        )
        .unwrap();
        assert_eq!(built.workspaces, Some(Vec::new()));
    }
}
