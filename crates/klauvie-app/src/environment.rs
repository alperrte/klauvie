//! What is installed on this computer, for the first setup. Runs only when the UI asks, on a
//! thread of its own so the runtime keeps answering, and never twice at the same time.

use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use klauvie_integrations::{
    BridgeState, BridgeTarget, Discovery, Environment, EnvironmentInput, HookState, Presence,
};
use tokio::{sync::Mutex, task::spawn_blocking, time::timeout};

use crate::{
    AppError,
    dto::{
        BridgeTargetView, BridgeView, EnvironmentView, FoundConfigurationView, HookView,
        PresenceView,
    },
    mapping::{editor_view, provider_view},
    trust,
};

/// Whoever asks this soon after a scan gets its result instead of another scan.
const REUSE: Duration = Duration::from_secs(2);

/// The last scan. Its lock is held while a scan runs, so later callers wait for that one.
#[derive(Clone, Default)]
pub struct Scans(Arc<Mutex<Option<(Instant, EnvironmentView)>>>);

impl Scans {
    /// Makes the next question look again, for a caller that just changed what a scan finds.
    /// Waits for a running scan first: its answer may be from before the change.
    pub async fn forget(self, limit: Duration) {
        if let Ok(mut last) = timeout(limit, self.0.lock()).await {
            *last = None;
        }
    }

    /// A scan that outlives `limit` ends on its own and still keeps a second one from starting.
    pub async fn run(
        self,
        limit: Duration,
        scan: impl FnOnce() -> EnvironmentView + Send + 'static,
    ) -> Result<EnvironmentView, AppError> {
        let answer = async {
            let mut last = self.0.lock_owned().await;
            if let Some((at, view)) = &*last
                && at.elapsed() < REUSE
            {
                return Ok(view.clone());
            }
            spawn_blocking(move || {
                let view = scan();
                *last = Some((Instant::now(), view.clone()));
                view
            })
            .await
            .map_err(|_| AppError::Internal)
        };
        timeout(limit, answer)
            .await
            .unwrap_or(Err(AppError::Timeout))
    }
}

/// Reads this computer. `projects` are untrusted workspace values.
pub fn scan(projects: &[String]) -> EnvironmentView {
    view(
        &input(),
        &trust::discover_configurations(projects.iter().map(String::as_str)),
        &trust::forwarder(),
    )
}

fn view(input: &EnvironmentInput, discovered: &Discovery, forwarder: &Path) -> EnvironmentView {
    let found = Environment::detect(input);
    let configurations = &discovered.configurations;
    EnvironmentView {
        claude_code: presence(found.claude_code),
        claude_code_extension: presence(found.claude_code_extension),
        codex: presence(found.codex),
        codex_extension: presence(found.codex_extension),
        vs_code: presence(found.vs_code),
        bridge: bridge(found.bridge),
        bridge_targets: BridgeTarget::all(input)
            .iter()
            .map(|target| BridgeTargetView {
                editor: editor_view(target.editor),
                state: bridge(target.state),
            })
            .collect(),
        configurations: configurations
            .iter()
            .map(|config| FoundConfigurationView {
                provider: provider_view(config.provider),
                configuration_id: config.wire_id(),
                scope: trust::scope_view(config.scope),
                hooks: match HookState::read(config, forwarder, &config.overlapping(configurations))
                {
                    HookState::Absent => HookView::Absent,
                    HookState::Installed { .. } => HookView::Installed,
                    HookState::Broken => HookView::Broken,
                    HookState::Unreadable => HookView::Unreadable,
                },
            })
            .collect(),
        unreadable: discovered
            .unreadable
            .iter()
            .copied()
            .map(provider_view)
            .collect(),
    }
}

fn bridge(state: BridgeState) -> BridgeView {
    match state {
        BridgeState::Current => BridgeView::Current,
        BridgeState::Outdated => BridgeView::Outdated,
        BridgeState::Missing => BridgeView::Missing,
        BridgeState::Undetermined => BridgeView::Undetermined,
    }
}

fn presence(found: Presence) -> PresenceView {
    match found {
        Presence::Found => PresenceView::Found,
        Presence::NotFound => PresenceView::NotFound,
        Presence::Undetermined => PresenceView::Undetermined,
    }
}

pub(crate) fn input() -> EnvironmentInput {
    let folder = trust::env_dir;
    EnvironmentInput {
        home: trust::user_home(),
        local_app_data: folder("LOCALAPPDATA"),
        roaming_app_data: folder("APPDATA"),
        program_files: ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(folder)
            .collect(),
        path: env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect::<Vec<PathBuf>>())
            .unwrap_or_default(),
        vscode_extensions: folder("VSCODE_EXTENSIONS"),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
        thread,
    };

    use klauvie_integrations::{DiscoveryInput, discover};

    use super::*;
    use crate::dto::{ProviderView, ScopeView};

    fn nothing() -> EnvironmentView {
        view(
            &EnvironmentInput::default(),
            &Discovery::default(),
            Path::new("klauvie-hook.exe"),
        )
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn simultaneous_and_quickly_repeated_questions_share_one_scan() {
        let scans = Scans::default();
        let count = Arc::new(AtomicUsize::new(0));
        let ask = || {
            let count = count.clone();
            scans.clone().run(Duration::from_secs(10), move || {
                count.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(50));
                nothing()
            })
        };
        block_on(async {
            let (first, second, third) = tokio::join!(ask(), ask(), ask());
            assert_eq!(first, Ok(nothing()));
            assert!(first == second && second == third);
            assert!(ask().await.is_ok());
        });
        assert_eq!(count.load(Ordering::SeqCst), 1);

        // Nor is one from before a change to a settings file.
        block_on(async {
            scans.clone().forget(Duration::from_secs(10)).await;
            assert!(ask().await.is_ok());
        });
        assert_eq!(count.load(Ordering::SeqCst), 2);

        // An older result is not reused.
        *scans.0.blocking_lock() = Instant::now().checked_sub(REUSE).map(|at| (at, nothing()));
        block_on(async { assert!(ask().await.is_ok()) });
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_scan_that_takes_too_long_is_reported_and_not_started_again() {
        let scans = Scans::default();
        let count = Arc::new(AtomicUsize::new(0));
        block_on(async {
            for _ in 0..3 {
                let count = count.clone();
                let result = scans.clone().run(Duration::from_millis(20), move || {
                    count.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(400));
                    nothing()
                });
                assert_eq!(result.await, Err(AppError::Timeout));
            }
        });
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    /// Installed, configured and unreadable stay separate answers, and no path leaves.
    #[test]
    fn findings_keep_their_meaning_and_name_no_path() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("Çağrı Işık");
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::create_dir_all(home.join("İş Projesi/.claude")).unwrap();
        fs::write(home.join(".claude/settings.json"), "{ broken").unwrap();
        // A file where the folder belongs.
        fs::write(home.join(".codex"), "").unwrap();
        let input = EnvironmentInput {
            home: Some(home.clone()),
            local_app_data: Some(home.join("AppData/Local")),
            roaming_app_data: Some(home.join("AppData/Roaming")),
            program_files: vec![home.join("Program Files")],
            ..EnvironmentInput::default()
        };
        let discovered = discover(&DiscoveryInput {
            home: Some(home.clone()),
            projects: vec![home.join("İş Projesi")],
            ..DiscoveryInput::default()
        });
        let found = view(&input, &discovered, &home.join("klauvie-hook.exe"));

        assert_eq!(found.claude_code, PresenceView::NotFound);
        assert_eq!(nothing().claude_code, PresenceView::Undetermined);
        assert_eq!(found.unreadable, [ProviderView::Codex]);
        let hooks: Vec<_> = found
            .configurations
            .iter()
            .map(|config| (config.provider, config.scope, config.hooks))
            .collect();
        assert_eq!(
            hooks,
            [
                (ProviderView::Claude, ScopeView::User, HookView::Broken),
                (ProviderView::Claude, ScopeView::Project, HookView::Absent),
            ]
        );
        let json = serde_json::to_string(&found).unwrap();
        for secret in ["Çağrı", "Projesi", ".claude", ":\\"] {
            assert!(!json.contains(secret), "{secret} leaves the backend");
        }
    }

    /// Reads the real computer and changes nothing: `cargo test -p klauvie-app --lib
    /// -- --ignored --nocapture time_of_a_real_scan`.
    #[test]
    #[ignore = "measures the computer it runs on"]
    fn time_of_a_real_scan() {
        let times: Vec<Duration> = (0..20)
            .map(|_| {
                let start = Instant::now();
                scan(&[]);
                start.elapsed()
            })
            .collect();
        let mut later = times[1..].to_vec();
        later.sort();
        println!(
            "first {:?}, then median {:?}, slowest {:?}",
            times[0],
            later[later.len() / 2],
            later[later.len() - 1]
        );
        assert!(times.iter().all(|time| *time < Duration::from_secs(1)));
    }
}
