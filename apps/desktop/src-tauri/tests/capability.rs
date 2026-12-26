//! Guards the frontend's permissions (DEC-022). Changing a permission must change this test.

use std::path::PathBuf;

use serde_json::{Value, json};

fn read_json(relative: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    let text = std::fs::read_to_string(&path).expect("file is readable");
    serde_json::from_str(&text).expect("file is valid JSON")
}

#[test]
fn main_capability_matches_snapshot() {
    let capability = read_json("capabilities/main.json");
    assert_eq!(capability["identifier"], json!("main"));
    assert_eq!(capability["windows"], json!(["main"]));
    assert_eq!(
        capability["permissions"],
        json!([
            "core:event:allow-listen",
            "core:event:allow-unlisten",
            "allow-dashboard",
            "allow-select-provider",
            "allow-show-more-sessions",
            "allow-session-notifications",
            "allow-show-more-notifications",
            "allow-health",
            "allow-mark-read",
            "allow-dismiss",
            "allow-rename-session",
            "allow-hide-session",
            "allow-forget-sessions",
            "allow-retention",
            "allow-set-retention",
            "allow-usage-limits",
            "allow-set-usage-notices",
            "allow-set-claude-limits",
            "allow-notification-center",
            "allow-change-notifications",
            "allow-acknowledge-pending-summary",
            "allow-retry-runtime",
            "allow-open-workspace-folder",
            "allow-open-session",
            "allow-panel-trust",
            "allow-check-panel-trust",
            "allow-approve-panel-trust",
            "allow-revoke-panel-trust",
            "allow-plan-provider-setup",
            "allow-apply-provider-setup",
            "allow-install-bridge",
            "allow-bridge-connected",
            "allow-onboarding",
            "allow-change-onboarding",
            "allow-environment",
            "allow-app-info",
            "allow-third-party-notices",
            "allow-check-for-updates",
            "allow-update-install",
            "allow-download-update",
            "allow-cancel-update",
            "allow-install-update",
            "allow-open-project-page",
            "allow-set-tray-language"
        ])
    );
    assert!(capability.get("remote").is_none(), "no remote origins");
}

/// The popup window gets six popup commands and event listening, nothing of the main window's
/// IPC (KL-012). Changing this list must change this test.
#[test]
fn popup_capability_matches_snapshot() {
    let capability = read_json("capabilities/popup.json");
    assert_eq!(capability["identifier"], json!("popup"));
    assert_eq!(capability["windows"], json!(["popup"]));
    assert_eq!(
        capability["permissions"],
        json!([
            "core:event:allow-listen",
            "core:event:allow-unlisten",
            "allow-popup-current",
            "allow-popup-open",
            "allow-popup-go",
            "allow-popup-close",
            "allow-popup-hold",
            "allow-popup-settled"
        ])
    );
    assert!(capability.get("remote").is_none(), "no remote origins");
}

#[test]
fn no_forbidden_permission_is_granted() {
    for file in ["capabilities/main.json", "capabilities/popup.json"] {
        let text = read_json(file)["permissions"].to_string();
        // `updater:` would let the page choose what is downloaded and installed.
        for forbidden in [
            "core:default",
            "opener",
            "shell",
            "fs:",
            "http",
            "dialog",
            "updater:",
        ] {
            assert!(!text.contains(forbidden), "{forbidden} must not be granted");
        }
    }
}

#[test]
fn only_the_main_and_popup_capabilities_are_enabled() {
    let config = read_json("tauri.conf.json");
    assert_eq!(
        config["app"]["security"]["capabilities"],
        json!(["main", "popup"])
    );
    assert_eq!(config["app"]["withGlobalTauri"], json!(false));
    assert_eq!(config["app"]["security"]["freezePrototype"], json!(true));
}

/// The key that signs every published version. Installed copies accept no other: changing it here
/// cuts them off from updates (docs/UPDATES.md).
const PUBLIC_UPDATE_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE4RDk4RjVBNTkzREUzNUUKUldSZTR6MVpXby9aR09HZTdSWDRQTTFFcGRlOGlrbVhEcVJrM2pscURZYkE5Z2M4K0JUcGRKdksK";

#[test]
fn the_updater_accepts_only_the_production_key_and_a_signed_version() {
    let updater = &read_json("tauri.conf.json")["plugins"]["updater"];
    assert_eq!(
        *updater,
        json!({
            "pubkey": PUBLIC_UPDATE_KEY,
            "endpoints": [],
            "requireSignedVersion": true,
            "windows": { "installMode": "passive" }
        })
    );
}

/// Every command declared in `build.rs` is enabled by exactly one `allow-` permission (in the
/// main or the popup capability, never both), and every one is registered in `src/lib.rs`. A new command must appear in all three places.
#[test]
fn every_declared_command_is_registered_and_permitted() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let build = std::fs::read_to_string(root.join("build.rs")).unwrap();
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    let list = build
        .split_once("const COMMANDS: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("build.rs declares COMMANDS")
        .0;
    let commands: Vec<&str> = list
        .split(',')
        .map(|item| item.trim().trim_matches('"'))
        .filter(|item| !item.is_empty())
        .collect();
    let app_permissions: Vec<String> = ["capabilities/main.json", "capabilities/popup.json"]
        .iter()
        .flat_map(|file| {
            read_json(file)["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .filter(|permission| permission.starts_with("allow-"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(app_permissions.len(), commands.len());
    for command in &commands {
        let permission = format!("allow-{}", command.replace('_', "-"));
        assert!(
            app_permissions.contains(&permission),
            "{permission} missing"
        );
        assert!(
            lib.contains(&format!("commands::{command},")),
            "{command} not registered"
        );
    }
}
