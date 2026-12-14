use std::path::PathBuf;

use swrayon::live::{Recorded, record};

fn out_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("swrayon-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn an_event_is_appended_without_the_session_key() {
    let out = out_dir("append");
    let body = r#"{"command":"SellRune","req":{"session_key":"secret","rune_id":[1]},"resp":{"ret_code":0}}"#;
    let recorded = record(body, &out).unwrap();
    assert_eq!(
        recorded,
        Recorded {
            command: "SellRune".into(),
            profile: false
        }
    );
    record(body, &out).unwrap();
    let journal = std::fs::read_to_string(out.join("events.jsonl")).unwrap();
    assert_eq!(journal.lines().count(), 2);
    assert!(!journal.contains("secret"));
    assert!(!out.join("profile.json").exists());
}

#[test]
fn a_login_writes_the_profile() {
    let out = out_dir("login");
    let body = r#"{"command":"HubUserLogin","req":{},"resp":{"session_key":"secret","wizard_info":{"wizard_id":7},"unit_list":[]}}"#;
    assert!(record(body, &out).unwrap().profile);
    let profile: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("profile.json")).unwrap()).unwrap();
    assert_eq!(profile["wizard_info"]["wizard_id"], 7);
    assert!(profile.get("session_key").is_none());
}

#[test]
fn a_login_without_units_keeps_the_previous_profile() {
    let out = out_dir("partial");
    let body = r#"{"command":"HubUserLogin","req":{},"resp":{"ret_code":0}}"#;
    assert!(!record(body, &out).unwrap().profile);
    assert!(!out.join("profile.json").exists());
}

#[test]
fn invalid_events_are_refused() {
    let out = out_dir("invalid");
    assert!(record("not json", &out).is_err());
    assert!(record(r#"{"req":{}}"#, &out).is_err());
}
