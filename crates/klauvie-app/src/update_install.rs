//! Installing a newer Klauvie: which addresses it may come from and how far it is. Downloading,
//! checking the signature and starting the installer are the work of Tauri's updater, which the
//! desktop shell drives; nothing here opens a connection.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use semver::Version;
use serde::Serialize;

use crate::ReleaseChannel;

/// The files of Klauvie's published versions, one folder for each version.
const DOWNLOADS: &str = "https://github.com/alperrte/klauvie/releases/download/";
/// Next to the installer in every published version: its address and its signature.
const MANIFEST: &str = "latest.json";
/// GitHub sends a download on to its own file servers, whose exact names change.
const FILE_SERVERS: &str = ".githubusercontent.com";
const RELEASE_HOST: &str = "github.com";
const MAX_REDIRECTS: usize = 5;
/// Several times the size of the installer with Vie's voice. A larger answer is not one.
const MAX_PACKAGE_BYTES: u64 = 200 * 1024 * 1024;
/// Often enough for a progress bar to look steady.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

/// Whether this copy can replace itself with a newer one. Fixed when it is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallSupport {
    Available,
    /// Built from the source code, so a published version is not its successor.
    Development,
    /// Built without the public key that a download is checked with.
    NoKey,
}

impl InstallSupport {
    pub fn of(channel: ReleaseChannel, public_key: &str) -> Self {
        if channel == ReleaseChannel::Development {
            Self::Development
        } else if public_key.trim().is_empty() {
            Self::NoKey
        } else {
            Self::Available
        }
    }
}

/// Why a newer version was not installed. The running version keeps working.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallProblem {
    /// No connection, or it broke off.
    Unreachable,
    /// The version is published without a file this computer can install.
    NotAvailable,
    /// The file is not signed with Klauvie's key for this version. It was thrown away.
    NotVerified,
    /// The download led to an address that is not Klauvie's release page.
    UnexpectedSource,
    TooLarge,
    /// Windows did not start the installer, for example because the disk is full.
    NotStarted,
}

/// How far the installation of a newer version is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InstallView {
    Idle,
    Downloading {
        version: String,
        /// Bytes, far below 2^53 because of [`MAX_PACKAGE_BYTES`].
        received: u64,
        total: Option<u64>,
    },
    /// Downloaded and its signature checked. Nothing is installed until the user says so.
    Ready {
        version: String,
    },
    /// The user agreed: Klauvie closes and its installer takes over.
    Installing {
        version: String,
    },
    Failed {
        version: String,
        reason: InstallProblem,
    },
}

/// Where the updater reads about `version`.
pub fn manifest_address(version: &Version) -> String {
    format!("{DOWNLOADS}v{version}/{MANIFEST}")
}

/// Whether `address` is a file of exactly this version of Klauvie. The signature decides what is
/// installed; this keeps a wrong manifest from having anything else downloaded.
pub fn is_package_of(version: &Version, address: &str) -> bool {
    address
        .strip_prefix(&format!("{DOWNLOADS}v{version}/"))
        .and_then(|file| file.strip_suffix(".exe"))
        .is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

/// Whether a request may be sent on to `host` after `followed` earlier redirects.
pub fn may_follow(scheme: &str, host: Option<&str>, followed: usize) -> bool {
    scheme == "https"
        && followed < MAX_REDIRECTS
        && host.is_some_and(|host| host == RELEASE_HOST || host.ends_with(FILE_SERVERS))
}

/// One download. What an earlier one still reports is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadId(u64);

/// What to do after a part of the download arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Nothing worth showing.
    Quiet,
    Show,
    /// The download is no longer wanted: cancelled, or larger than an installer can be.
    Stop,
}

enum Step<P> {
    Idle,
    Downloading {
        version: Version,
        received: u64,
        total: Option<u64>,
        shown: Option<Instant>,
    },
    Ready {
        version: Version,
        package: P,
    },
    Installing {
        version: Version,
    },
    Failed {
        version: Version,
        reason: InstallProblem,
    },
}

struct State<P> {
    downloads: u64,
    step: Step<P>,
}

/// Keeps the one installation there can be. `P` is the checked download, kept in memory only.
pub struct UpdateInstall<P>(Mutex<State<P>>);

impl<P> Default for UpdateInstall<P> {
    fn default() -> Self {
        Self(Mutex::new(State {
            downloads: 0,
            step: Step::Idle,
        }))
    }
}

impl<P> UpdateInstall<P> {
    pub fn view(&self) -> InstallView {
        match &self.lock().step {
            Step::Idle => InstallView::Idle,
            Step::Downloading {
                version,
                received,
                total,
                ..
            } => InstallView::Downloading {
                version: version.to_string(),
                received: *received,
                total: *total,
            },
            Step::Ready { version, .. } => InstallView::Ready {
                version: version.to_string(),
            },
            Step::Installing { version } => InstallView::Installing {
                version: version.to_string(),
            },
            Step::Failed { version, reason } => InstallView::Failed {
                version: version.to_string(),
                reason: *reason,
            },
        }
    }

    /// Starts a download, unless one is running, waits to be installed or is being installed.
    pub fn begin(&self, version: Version) -> Option<DownloadId> {
        let mut state = self.lock();
        if !matches!(state.step, Step::Idle | Step::Failed { .. }) {
            return None;
        }
        state.downloads += 1;
        state.step = Step::Downloading {
            version,
            received: 0,
            total: None,
            shown: None,
        };
        Some(DownloadId(state.downloads))
    }

    /// `length` more bytes arrived, of `total` when the server said how many there are.
    pub fn received(&self, id: DownloadId, length: usize, total: Option<u64>) -> Progress {
        let mut state = self.lock();
        if state.downloads != id.0 {
            return Progress::Stop;
        }
        let Step::Downloading {
            version,
            received,
            total: known,
            shown,
        } = &mut state.step
        else {
            return Progress::Stop;
        };
        *received = received.saturating_add(length as u64);
        // A size that has already been passed is not one.
        *known = total.filter(|total| total >= received);
        if *received > MAX_PACKAGE_BYTES || total.is_some_and(|total| total > MAX_PACKAGE_BYTES) {
            state.step = Step::Failed {
                version: version.clone(),
                reason: InstallProblem::TooLarge,
            };
            return Progress::Stop;
        }
        if shown.is_some_and(|shown| shown.elapsed() < PROGRESS_INTERVAL) {
            return Progress::Quiet;
        }
        *shown = Some(Instant::now());
        Progress::Show
    }

    /// The end of a download. Returns whether it still counted.
    pub fn finish(&self, id: DownloadId, result: Result<P, InstallProblem>) -> bool {
        let mut state = self.lock();
        if state.downloads != id.0 {
            return false;
        }
        let Step::Downloading { version, .. } = &state.step else {
            return false;
        };
        let version = version.clone();
        state.step = match result {
            Ok(package) => Step::Ready { version, package },
            Err(reason) => Step::Failed { version, reason },
        };
        true
    }

    /// Back to the start; a checked download is thrown away. An installation that has begun
    /// cannot be cancelled.
    pub fn cancel(&self) {
        let mut state = self.lock();
        if !matches!(state.step, Step::Installing { .. }) {
            state.step = Step::Idle;
        }
    }

    /// Hands out the checked download, once, to install it.
    pub fn take_ready(&self) -> Option<P> {
        let mut state = self.lock();
        match std::mem::replace(&mut state.step, Step::Idle) {
            Step::Ready { version, package } => {
                state.step = Step::Installing { version };
                Some(package)
            }
            other => {
                state.step = other;
                None
            }
        }
    }

    /// Windows did not start the installer.
    pub fn not_started(&self) {
        let mut state = self.lock();
        if let Step::Installing { version } = &state.step {
            state.step = Step::Failed {
                version: version.clone(),
                reason: InstallProblem::NotStarted,
            };
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State<P>> {
        // Every change is a single assignment, so a panic elsewhere leaves no half-made state.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn started(install: &UpdateInstall<&'static str>) -> DownloadId {
        install.begin(version("0.1.0-beta.2")).unwrap()
    }

    #[test]
    fn only_a_published_copy_with_a_key_installs_updates() {
        let of = InstallSupport::of;
        for channel in [ReleaseChannel::Stable, ReleaseChannel::Prerelease] {
            assert_eq!(of(channel, "key"), InstallSupport::Available);
            assert_eq!(of(channel, ""), InstallSupport::NoKey);
            assert_eq!(of(channel, " \n"), InstallSupport::NoKey);
        }
        assert_eq!(
            of(ReleaseChannel::Development, "key"),
            InstallSupport::Development
        );
    }

    #[test]
    fn a_package_comes_from_the_folder_of_its_own_version() {
        let wanted = version("0.1.0-beta.2");
        let folder = "https://github.com/alperrte/klauvie/releases/download/v0.1.0-beta.2/";
        assert_eq!(manifest_address(&wanted), format!("{folder}latest.json"));
        assert!(is_package_of(
            &wanted,
            &format!("{folder}Klauvie_0.1.0-beta.2_x64-setup.exe")
        ));
        for address in [
            "https://github.com/alperrte/klauvie/releases/download/v0.1.0-beta.1/Klauvie.exe",
            "https://github.com/someone/klauvie/releases/download/v0.1.0-beta.2/Klauvie.exe",
            "http://github.com/alperrte/klauvie/releases/download/v0.1.0-beta.2/Klauvie.exe",
            "https://github.com.example.com/alperrte/klauvie/releases/download/v0.1.0-beta.2/K.exe",
            &format!("{folder}../v0.1.0-beta.1/Klauvie.exe"),
            &format!("{folder}..%2fv0.1.0-beta.1%2fKlauvie.exe"),
            &format!("{folder}Klauvie.msi"),
            &format!("{folder}Klauvie.exe?from=elsewhere"),
            &format!("{folder}.exe"),
        ] {
            assert!(!is_package_of(&wanted, address), "{address}");
        }
    }

    #[test]
    fn redirects_stay_on_github_and_end() {
        let follow = |scheme, host| may_follow(scheme, Some(host), 0);
        assert!(follow("https", "github.com"));
        assert!(follow("https", "release-assets.githubusercontent.com"));
        assert!(!follow("http", "github.com"));
        for host in [
            "example.com",
            "github.com.example.com",
            "notgithub.com",
            "evilgithubusercontent.com",
            "githubusercontent.com.example.com",
        ] {
            assert!(!follow("https", host), "{host}");
        }
        assert!(!may_follow("https", None, 0));
        assert!(may_follow("https", Some("github.com"), MAX_REDIRECTS - 1));
        assert!(!may_follow("https", Some("github.com"), MAX_REDIRECTS));
    }

    #[test]
    fn a_download_is_installed_once_and_only_after_it_was_checked() {
        let install = UpdateInstall::default();
        let id = started(&install);
        assert!(install.take_ready().is_none());
        assert_eq!(install.received(id, 10, Some(30)), Progress::Show);
        assert_eq!(install.received(id, 10, Some(30)), Progress::Quiet);
        assert_eq!(
            install.view(),
            InstallView::Downloading {
                version: "0.1.0-beta.2".into(),
                received: 20,
                total: Some(30)
            }
        );
        assert!(install.begin(version("0.1.0")).is_none());

        assert!(install.finish(id, Ok("package")));
        assert_eq!(
            install.view(),
            InstallView::Ready {
                version: "0.1.0-beta.2".into()
            }
        );
        assert!(install.begin(version("0.1.0")).is_none());
        assert_eq!(install.take_ready(), Some("package"));
        assert!(install.take_ready().is_none());
    }

    #[test]
    fn an_installation_that_has_begun_ends_only_with_its_own_failure() {
        let install = UpdateInstall::default();
        let id = started(&install);
        install.not_started();
        assert!(install.finish(id, Ok("package")));
        install.take_ready().unwrap();
        let installing = InstallView::Installing {
            version: "0.1.0-beta.2".into(),
        };
        assert_eq!(install.view(), installing);
        install.cancel();
        assert!(install.begin(version("0.1.0")).is_none());
        assert_eq!(install.view(), installing);

        install.not_started();
        assert_eq!(
            install.view(),
            InstallView::Failed {
                version: "0.1.0-beta.2".into(),
                reason: InstallProblem::NotStarted
            }
        );
        started(&install);
    }

    #[test]
    fn a_cancelled_download_changes_nothing_any_more() {
        let install = UpdateInstall::default();
        let old = started(&install);
        install.cancel();
        assert_eq!(install.received(old, 10, None), Progress::Stop);
        assert!(!install.finish(old, Ok("old")));
        assert_eq!(install.view(), InstallView::Idle);

        // Nor does it get into the next one.
        let new = started(&install);
        assert_eq!(install.received(old, 10, None), Progress::Stop);
        assert!(!install.finish(old, Err(InstallProblem::Unreachable)));
        assert!(install.finish(new, Ok("new")));
        install.cancel();
        assert!(install.take_ready().is_none());
    }

    #[test]
    fn a_failed_download_says_why_and_can_be_repeated() {
        let install = UpdateInstall::default();
        let id = started(&install);
        assert!(install.finish(id, Err(InstallProblem::NotVerified)));
        assert_eq!(
            install.view(),
            InstallView::Failed {
                version: "0.1.0-beta.2".into(),
                reason: InstallProblem::NotVerified
            }
        );
        assert!(install.take_ready().is_none());
        started(&install);
    }

    #[test]
    fn a_download_that_is_too_large_stops() {
        let too_large = InstallView::Failed {
            version: "0.1.0-beta.2".into(),
            reason: InstallProblem::TooLarge,
        };
        // Announced as too large, and larger than any announcement.
        for (length, total) in [
            (1, Some(MAX_PACKAGE_BYTES + 1)),
            (MAX_PACKAGE_BYTES as usize + 1, None),
        ] {
            let install = UpdateInstall::default();
            let id = started(&install);
            assert_eq!(install.received(id, length, total), Progress::Stop);
            assert!(!install.finish(id, Ok("package")));
            assert_eq!(install.view(), too_large);
        }
    }

    #[test]
    fn a_wrong_size_is_not_shown() {
        let install = UpdateInstall::default();
        let id = started(&install);
        install.received(id, 20, Some(10));
        assert_eq!(
            install.view(),
            InstallView::Downloading {
                version: "0.1.0-beta.2".into(),
                received: 20,
                total: None
            }
        );
    }

    #[test]
    fn the_ui_contract_is_tagged_and_camel_case() {
        let json = |view| serde_json::to_value::<InstallView>(view).unwrap();
        assert_eq!(
            json(InstallView::Idle),
            serde_json::json!({ "kind": "idle" })
        );
        assert_eq!(
            json(InstallView::Failed {
                version: "0.2.0".into(),
                reason: InstallProblem::UnexpectedSource
            }),
            serde_json::json!({ "kind": "failed", "version": "0.2.0", "reason": "unexpectedSource" })
        );
        assert_eq!(
            serde_json::to_value(InstallSupport::NoKey).unwrap(),
            serde_json::json!("noKey")
        );
    }
}
