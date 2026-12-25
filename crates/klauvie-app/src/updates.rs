//! Whether a newer Klauvie has been published. It only compares version numbers: nothing is
//! downloaded or installed here (that is `update_install`).

use std::sync::{Mutex, PoisonError, atomic::AtomicBool};

use klauvie_domain::content::ContentText;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::{AppError, turn::Turn};

/// Longer notes are cut; the whole text is on the release page.
const MAX_NOTES_BYTES: usize = 4000;

/// Which versions this copy is told about. Fixed when it is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseChannel {
    /// A published version. Hears only of other stable versions.
    Stable,
    /// A published trial version. Hears of trial and stable versions.
    Prerelease,
    /// Built from the source code, not published.
    Development,
}

impl ReleaseChannel {
    /// `name` is what the release build was given. A copy that does not say it is published is
    /// a development build, so a local build can never pass for a release.
    pub fn from_build(name: Option<&str>) -> Self {
        match name {
            Some("stable") => Self::Stable,
            Some("prerelease") => Self::Prerelease,
            _ => Self::Development,
        }
    }
}

/// What a finished check found out. It never says "up to date": only that nothing newer is
/// published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateView {
    /// No version has been published at all.
    NoReleases,
    NothingNewer,
    Newer {
        version: String,
        prerelease: bool,
        /// What was written about the version on its release page. Untrusted plain text.
        notes: Option<String>,
    },
}

/// Why it is unknown whether a newer version exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateProblem {
    /// GitHub did not answer, for example without a connection.
    Unreachable,
    /// GitHub answers no more questions from this network for up to an hour.
    TooManyRequests,
    /// The answer is not a list of versions this copy understands.
    UnexpectedAnswer,
    /// This computer has nothing to ask GitHub with.
    Unsupported,
}

/// Where the list of published versions comes from.
pub trait ReleaseFeed: Send + Sync + 'static {
    /// The list as GitHub's releases API writes it. Untrusted. May block for some seconds.
    fn read(&self) -> Result<Vec<u8>, UpdateProblem>;
}

/// Checks for a newer version, one check at a time.
pub struct UpdateChecker {
    feed: Box<dyn ReleaseFeed>,
    busy: AtomicBool,
    /// The newest version the last answer named, so the UI never says which one to install.
    found: Mutex<Option<Version>>,
}

impl UpdateChecker {
    pub fn new(feed: impl ReleaseFeed) -> Self {
        Self {
            feed: Box::new(feed),
            busy: AtomicBool::new(false),
            found: Mutex::new(None),
        }
    }

    pub fn check(
        &self,
        current: &Version,
        channel: ReleaseChannel,
    ) -> Result<UpdateView, AppError> {
        let _turn = Turn::take(&self.busy)?;
        let answer = self
            .feed
            .read()
            .and_then(|list| newest(&list, current, channel))
            .map_err(|reason| AppError::Update { reason })?;
        let (view, found) = answer.into_view();
        *self.lock() = found;
        Ok(view)
    }

    /// The newer version the last finished check found.
    pub fn found(&self) -> Option<Version> {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Version>> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The part of a GitHub release that is read. Everything else in the answer is ignored.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    /// Missing or `null` when nothing was written.
    #[serde(default)]
    body: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Published {
    version: Version,
    prerelease: bool,
    notes: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    NoReleases,
    NothingNewer,
    Newer(Published),
}

impl Answer {
    fn into_view(self) -> (UpdateView, Option<Version>) {
        match self {
            Self::NoReleases => (UpdateView::NoReleases, None),
            Self::NothingNewer => (UpdateView::NothingNewer, None),
            Self::Newer(found) => (
                UpdateView::Newer {
                    version: found.version.to_string(),
                    prerelease: found.prerelease,
                    notes: found.notes,
                },
                Some(found.version),
            ),
        }
    }
}

impl Release {
    /// `v1.2.3` or `1.2.3`; any other tag is not a version of Klauvie.
    fn published(self) -> Option<Published> {
        let version = Version::parse(self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name));
        let version = version.ok()?;
        // `1.2.3-beta.1` is a trial version even when nobody marked it as one on GitHub.
        let prerelease = self.prerelease || !version.pre.is_empty();
        Some(Published {
            version,
            prerelease,
            notes: self
                .body
                .and_then(|body| ContentText::bounded(&body, MAX_NOTES_BYTES))
                .map(|(notes, _)| notes.as_str().to_owned()),
        })
    }
}

fn newest(
    list: &[u8],
    current: &Version,
    channel: ReleaseChannel,
) -> Result<Answer, UpdateProblem> {
    let mut releases: Vec<Release> =
        serde_json::from_slice(list).map_err(|_| UpdateProblem::UnexpectedAnswer)?;
    releases.retain(|release| !release.draft);
    if releases.is_empty() {
        return Ok(Answer::NoReleases);
    }
    let published: Vec<Published> = releases
        .into_iter()
        .filter_map(Release::published)
        .collect();
    if published.is_empty() {
        return Err(UpdateProblem::UnexpectedAnswer);
    }
    // SemVer precedence, which leaves build metadata (after `+`) out.
    let newest = published
        .into_iter()
        .filter(|found| channel != ReleaseChannel::Stable || !found.prerelease)
        .filter(|found| found.version.cmp_precedence(current).is_gt())
        .max_by(|a, b| a.version.cmp_precedence(&b.version));
    Ok(newest.map_or(Answer::NothingNewer, Answer::Newer))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Result<&'static str, UpdateProblem>);

    impl ReleaseFeed for Fixed {
        fn read(&self) -> Result<Vec<u8>, UpdateProblem> {
            self.0.map(|list| list.as_bytes().to_vec())
        }
    }

    /// Each entry is a tag, with `draft` or `pre` after it when GitHub marks it so.
    fn list(tags: &[&str]) -> Vec<u8> {
        let entries: Vec<_> = tags
            .iter()
            .map(|entry| {
                let (tag, mark) = entry.split_once(' ').unwrap_or((entry, ""));
                serde_json::json!({
                    "tag_name": tag, "draft": mark == "draft", "prerelease": mark == "pre"
                })
            })
            .collect();
        serde_json::to_vec(&entries).unwrap()
    }

    fn found(tags: &[&str], current: &str, channel: ReleaseChannel) -> UpdateView {
        newest(&list(tags), &Version::parse(current).unwrap(), channel)
            .unwrap()
            .into_view()
            .0
    }

    fn newer(version: &str, prerelease: bool) -> UpdateView {
        UpdateView::Newer {
            version: version.into(),
            prerelease,
            notes: None,
        }
    }

    #[test]
    fn versions_are_compared_as_numbers_and_not_as_text() {
        let stable = ReleaseChannel::Stable;
        assert_eq!(
            found(&["v0.9.0", "v0.10.0", "v0.2.0"], "0.9.0", stable),
            newer("0.10.0", false)
        );
        for current in ["0.10.0", "0.11.0", "1.0.0"] {
            assert_eq!(
                found(&["v0.10.0"], current, stable),
                UpdateView::NothingNewer
            );
        }
        // The finished version comes after its own trial versions.
        assert_eq!(
            found(&["1.0.0"], "1.0.0-beta.2", stable),
            newer("1.0.0", false)
        );
        assert_eq!(
            found(&["v1.0.0+build.7"], "1.0.0", stable),
            UpdateView::NothingNewer
        );
    }

    #[test]
    fn trial_versions_are_counted_and_end_at_the_finished_one() {
        for (older, newest) in [
            ("0.1.0-beta.1", "0.1.0-beta.2"),
            ("0.1.0-beta.9", "0.1.0-beta.10"),
            ("0.1.0-beta.10", "0.1.0"),
            ("0.1.0", "0.1.1"),
            ("0.1.9", "0.1.10"),
        ] {
            let tag = format!("v{newest}");
            let trial = newest.contains('-');
            assert_eq!(
                found(&[&tag], older, ReleaseChannel::Prerelease),
                newer(newest, trial),
                "{older} -> {newest}"
            );
            // Never the other way round.
            let tag = format!("v{older}");
            assert_eq!(
                found(&[&tag], newest, ReleaseChannel::Prerelease),
                UpdateView::NothingNewer,
                "{newest} -> {older}"
            );
        }
    }

    #[test]
    fn notes_are_shown_as_harmless_text() {
        let notes = |body: serde_json::Value| {
            let list = serde_json::json!([{
                "tag_name": "v0.2.0", "draft": false, "prerelease": false, "body": body
            }]);
            let answer = newest(
                &serde_json::to_vec(&list).unwrap(),
                &Version::new(0, 1, 0),
                ReleaseChannel::Stable,
            );
            let UpdateView::Newer { notes, .. } = answer.unwrap().into_view().0 else {
                panic!("a newer version")
            };
            notes
        };
        assert_eq!(
            notes("New:\r\n- <b>tray</b>\u{202E}\u{7}\n".into()).as_deref(),
            Some("New:\n- <b>tray</b>")
        );
        for empty in [serde_json::Value::Null, "".into(), " \r\n".into()] {
            assert_eq!(notes(empty), None);
        }
        let long = notes("ş".repeat(MAX_NOTES_BYTES).into()).unwrap();
        assert!(long.len() <= MAX_NOTES_BYTES && long.ends_with('…'));
    }

    #[test]
    fn the_found_version_is_the_one_of_the_last_answer() {
        struct Answers(Mutex<Vec<Result<Vec<u8>, UpdateProblem>>>);
        impl ReleaseFeed for Answers {
            fn read(&self) -> Result<Vec<u8>, UpdateProblem> {
                self.0.lock().unwrap().remove(0)
            }
        }
        let checker = UpdateChecker::new(Answers(Mutex::new(vec![
            Ok(list(&["v0.2.0"])),
            Err(UpdateProblem::Unreachable),
            Ok(list(&["v0.1.0"])),
        ])));
        let found = || {
            let _ = checker.check(&Version::new(0, 1, 0), ReleaseChannel::Stable);
            checker.found()
        };
        assert_eq!(found(), Some(Version::new(0, 2, 0)));
        // Without an answer the version found before still exists.
        assert_eq!(found(), Some(Version::new(0, 2, 0)));
        assert_eq!(found(), None);
    }

    #[test]
    fn a_stable_copy_never_hears_of_trial_versions() {
        // The second is only marked by its number, the third only by GitHub.
        let tags = ["v0.2.0", "v0.4.0-beta.1", "v0.3.0 pre"];
        assert_eq!(
            found(&tags, "0.1.0", ReleaseChannel::Stable),
            newer("0.2.0", false)
        );
        assert_eq!(
            found(&tags[1..], "0.1.0", ReleaseChannel::Stable),
            UpdateView::NothingNewer
        );
        for channel in [ReleaseChannel::Prerelease, ReleaseChannel::Development] {
            assert_eq!(found(&tags, "0.1.0", channel), newer("0.4.0-beta.1", true));
        }
    }

    #[test]
    fn drafts_do_not_count_as_published() {
        let stable = ReleaseChannel::Stable;
        assert_eq!(found(&[], "0.1.0", stable), UpdateView::NoReleases);
        assert_eq!(
            found(&["v9.0.0 draft"], "0.1.0", stable),
            UpdateView::NoReleases
        );
        assert_eq!(
            found(&["v9.0.0 draft", "v0.1.0"], "0.1.0", stable),
            UpdateView::NothingNewer
        );
    }

    #[test]
    fn an_answer_that_is_not_understood_is_a_problem_and_not_a_result() {
        let current = Version::new(0, 1, 0);
        let only_unknown = list(&["nightly", "v1.2"]);
        let answers: [&[u8]; 5] = [
            b"",
            b"<html>",
            b"{\"message\":\"Not Found\"}",
            b"[{\"tag_name\":\"v1.0.0\"}]",
            &only_unknown,
        ];
        for answer in answers {
            assert_eq!(
                newest(answer, &current, ReleaseChannel::Stable),
                Err(UpdateProblem::UnexpectedAnswer)
            );
        }
        // One tag of another kind does not hide the versions next to it.
        assert_eq!(
            found(&["nightly", "v0.2.0"], "0.1.0", ReleaseChannel::Stable),
            newer("0.2.0", false)
        );
    }

    #[test]
    fn a_problem_reaches_the_ui_and_the_next_check_can_run() {
        let current = Version::new(0, 1, 0);
        let checker = UpdateChecker::new(Fixed(Err(UpdateProblem::Unreachable)));
        for _ in 0..2 {
            assert_eq!(
                checker.check(&current, ReleaseChannel::Stable),
                Err(AppError::Update {
                    reason: UpdateProblem::Unreachable
                })
            );
        }
        let checker = UpdateChecker::new(Fixed(Ok("[]")));
        let turn = Turn::take(&checker.busy).unwrap();
        assert_eq!(
            checker.check(&current, ReleaseChannel::Stable),
            Err(AppError::RateLimited)
        );
        drop(turn);
        assert_eq!(
            checker.check(&current, ReleaseChannel::Stable),
            Ok(UpdateView::NoReleases)
        );
    }

    #[test]
    fn a_build_that_does_not_name_its_channel_is_a_development_build() {
        for (name, channel) in [
            (Some("stable"), ReleaseChannel::Stable),
            (Some("prerelease"), ReleaseChannel::Prerelease),
            (Some("Stable"), ReleaseChannel::Development),
            (Some(""), ReleaseChannel::Development),
            (None, ReleaseChannel::Development),
        ] {
            assert_eq!(ReleaseChannel::from_build(name), channel);
        }
    }

    #[test]
    fn the_ui_contract_is_tagged_and_camel_case() {
        assert_eq!(
            serde_json::to_value(newer("0.2.0", false)).unwrap(),
            serde_json::json!({ "kind": "newer", "version": "0.2.0", "prerelease": false, "notes": null })
        );
        assert_eq!(
            serde_json::to_value(UpdateView::NothingNewer).unwrap(),
            serde_json::json!({ "kind": "nothingNewer" })
        );
        assert_eq!(
            serde_json::to_value(AppError::Update {
                reason: UpdateProblem::TooManyRequests
            })
            .unwrap(),
            serde_json::json!({ "kind": "update", "reason": "tooManyRequests" })
        );
    }
}
