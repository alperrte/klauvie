//! Drives Tauri's updater: it downloads a newer version, checks its signature and starts its
//! installer. The rules and the progress are in `klauvie_app::update_install`. The front end has
//! no permission of the updater plugin itself, only the commands that call this module.

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use klauvie_app::{
    AppError, DownloadId, InstallProblem, InstallSupport, InstallView, Progress, ReleaseChannel,
    RuntimeService, UpdateChecker, UpdateInstall, is_package_of, manifest_address, may_follow,
};
use reqwest::{ClientBuilder, redirect};
use semver::Version;
use tauri::{AppHandle, Emitter, Manager, Url, Wry, async_runtime::JoinHandle};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::{SHUTDOWN_WAIT, window::MAIN_WINDOW};

/// Event with the current `InstallView`, for the main window.
const INSTALL_EVENT: &str = "update://changed";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Without a single byte for this long, the connection is gone.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(20);

struct Package {
    update: Update,
    bytes: Vec<u8>,
}

/// The one update that can be under way, kept in Tauri state.
#[derive(Default)]
pub struct Updates {
    install: UpdateInstall<Package>,
    /// Held while a download starts or stops, so that a stop always meets its task.
    download: Mutex<Option<JoinHandle<()>>>,
    /// The runtime was shut down for an installer.
    runtime_closed: AtomicBool,
}

impl Updates {
    pub fn view(&self) -> InstallView {
        self.install.view()
    }

    fn download(&self) -> std::sync::MutexGuard<'_, Option<JoinHandle<()>>> {
        self.download.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether this copy installs updates: a published build that was given the public key.
pub fn support(app: &AppHandle<Wry>, channel: ReleaseChannel) -> InstallSupport {
    let key = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater["pubkey"].as_str())
        .unwrap_or_default();
    InstallSupport::of(channel, key)
}

/// Downloads the version the last check found. Only called because the user asked for it.
pub fn start_download(app: &AppHandle<Wry>) -> Result<(), AppError> {
    let version = app
        .state::<UpdateChecker>()
        .found()
        .ok_or(AppError::NotFound)?;
    let updates = app.state::<Updates>();
    let mut download = updates.download();
    let id = updates
        .install
        .begin(version.clone())
        .ok_or(AppError::RateLimited)?;
    show(app);
    let handle = app.clone();
    *download = Some(tauri::async_runtime::spawn(async move {
        let result = fetch(&handle, id, &version).await;
        if handle.state::<Updates>().install.finish(id, result) {
            show(&handle);
        }
    }));
    Ok(())
}

/// Stops a download, or throws away one that is ready.
pub fn cancel(app: &AppHandle<Wry>) {
    let updates = app.state::<Updates>();
    updates.install.cancel();
    if let Some(task) = updates.download().take() {
        task.abort();
    }
    show(app);
}

/// Closes Klauvie and starts the installer, which opens the new version. Only called because the
/// user agreed to exactly this. Returns only when the installer did not start.
pub fn install(app: &AppHandle<Wry>) -> Result<(), AppError> {
    let updates = app.state::<Updates>();
    let Package { update, bytes } = updates.install.take_ready().ok_or(AppError::NotFound)?;
    show(app);
    // Ends the process when the installer runs, after `prepare_to_exit`.
    if let Err(error) = update.install(bytes) {
        eprintln!("Klauvie could not start the installer: {error}");
    }
    updates.install.not_started();
    if updates.runtime_closed.load(Ordering::Acquire) {
        // Only a new start brings the monitoring back.
        app.restart();
    }
    show(app);
    Ok(())
}

/// The runtime closes the database and the pipe before the installer replaces the program.
fn prepare_to_exit(app: &AppHandle<Wry>) {
    if let Some(service) = app.try_state::<RuntimeService>() {
        let _ = service.shutdown(SHUTDOWN_WAIT);
    }
    app.state::<Updates>()
        .runtime_closed
        .store(true, Ordering::Release);
    app.cleanup_before_exit();
}

async fn fetch(
    app: &AppHandle<Wry>,
    id: DownloadId,
    version: &Version,
) -> Result<Package, InstallProblem> {
    let address =
        Url::parse(&manifest_address(version)).map_err(|_| InstallProblem::NotAvailable)?;
    let exiting = app.clone();
    let update = app
        .updater_builder()
        .endpoints(vec![address])
        .map_err(problem)?
        .timeout(MANIFEST_TIMEOUT)
        .configure_client(restrict)
        .on_before_exit(move || prepare_to_exit(&exiting))
        .build()
        .map_err(problem)?
        .check()
        .await
        .map_err(problem)?
        .ok_or(InstallProblem::NotAvailable)?;
    if update.version != version.to_string() {
        return Err(InstallProblem::NotAvailable);
    }
    if !is_package_of(version, update.download_url.as_str()) {
        return Err(InstallProblem::UnexpectedSource);
    }
    // Downloads into memory and checks the signature, also that it is one for this version.
    let bytes = update
        .download(
            |length, total| match app.state::<Updates>().install.received(id, length, total) {
                Progress::Quiet => {}
                Progress::Show => show(app),
                Progress::Stop => stop(app),
            },
            || {},
        )
        .await
        .map_err(|error| match error {
            // An answer that breaks off counts as one that cannot be decoded.
            Error::Reqwest(error) if error.is_decode() => InstallProblem::Unreachable,
            error => problem(error),
        })?;
    Ok(Package { update, bytes })
}

/// Ends the running download at its next step; its result no longer counts.
fn stop(app: &AppHandle<Wry>) {
    if let Some(task) = app.state::<Updates>().download().take() {
        task.abort();
    }
    show(app);
}

/// Every request of the updater: only HTTPS, only GitHub, and never waiting without an end.
fn restrict(client: ClientBuilder) -> ClientBuilder {
    client
        .https_only(true)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // The updater's own name for itself carries its version; GitHub needs only a name.
        .user_agent("Klauvie")
        .redirect(redirect::Policy::custom(|attempt| {
            let next = attempt.url();
            if may_follow(next.scheme(), next.host_str(), attempt.previous().len() - 1) {
                attempt.follow()
            } else {
                attempt.error("not one of GitHub's download servers")
            }
        }))
}

fn problem(error: Error) -> InstallProblem {
    match error {
        Error::Reqwest(error) if error.is_redirect() => InstallProblem::UnexpectedSource,
        Error::Reqwest(error) if error.is_decode() => InstallProblem::NotAvailable,
        Error::Reqwest(_) => InstallProblem::Unreachable,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => InstallProblem::NotVerified,
        _ => InstallProblem::NotAvailable,
    }
}

fn show(app: &AppHandle<Wry>) {
    let view = app.state::<Updates>().view();
    if let Err(error) = app.emit_to(MAIN_WINDOW, INSTALL_EVENT, view) {
        eprintln!("Klauvie could not notify its window: {error}");
    }
}
