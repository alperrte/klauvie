//! Declares the application commands so each needs its own permission in a capability.
//! Without an app manifest Tauri would allow every registered command.

/// Every `#[tauri::command]` of `src/commands.rs`. `tests/capability.rs` checks the list.
const COMMANDS: &[&str] = &[
    "dashboard",
    "select_provider",
    "show_more_sessions",
    "session_notifications",
    "show_more_notifications",
    "health",
    "mark_read",
    "dismiss",
    "rename_session",
    "hide_session",
    "forget_sessions",
    "retention",
    "set_retention",
    "usage_limits",
    "set_usage_notices",
    "set_claude_limits",
    "notification_center",
    "change_notifications",
    "acknowledge_pending_summary",
    "retry_runtime",
    "open_workspace_folder",
    "open_session",
    "panel_trust",
    "check_panel_trust",
    "approve_panel_trust",
    "revoke_panel_trust",
    "plan_provider_setup",
    "apply_provider_setup",
    "install_bridge",
    "bridge_connected",
    "onboarding",
    "change_onboarding",
    "environment",
    "app_info",
    "third_party_notices",
    "check_for_updates",
    "update_install",
    "download_update",
    "cancel_update",
    "install_update",
    "open_project_page",
    "set_tray_language",
    "popup_current",
    "popup_open",
    "popup_go",
    "popup_close",
    "popup_hold",
    "popup_settled",
];

/// Asking the Claude account for limits is not cleared for distribution, so a build for a
/// release channel must not contain it.
fn refuse_personal_release() {
    println!("cargo:rerun-if-env-changed=KLAUVIE_RELEASE_CHANNEL");
    let personal = std::env::var_os("CARGO_FEATURE_PERSONAL_CLAUDE_LIMITS").is_some();
    let channel = std::env::var("KLAUVIE_RELEASE_CHANNEL").unwrap_or_default();
    assert!(
        !personal || !matches!(channel.as_str(), "stable" | "prerelease"),
        "the personal-claude-limits feature cannot be part of a {channel} release"
    );
}

fn main() {
    refuse_personal_release();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run the Tauri build script");
}
