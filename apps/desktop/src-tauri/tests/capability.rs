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
        json!(["core:event:allow-listen", "core:event:allow-unlisten"])
    );
    assert!(capability.get("remote").is_none(), "no remote origins");
}

#[test]
fn no_forbidden_permission_is_granted() {
    let text = read_json("capabilities/main.json")["permissions"].to_string();
    for forbidden in ["core:default", "opener", "shell", "fs:", "http", "dialog"] {
        assert!(!text.contains(forbidden), "{forbidden} must not be granted");
    }
}

#[test]
fn only_the_main_capability_is_enabled() {
    let config = read_json("tauri.conf.json");
    assert_eq!(config["app"]["security"]["capabilities"], json!(["main"]));
    assert_eq!(config["app"]["withGlobalTauri"], json!(false));
    assert_eq!(config["app"]["security"]["freezePrototype"], json!(true));
}
