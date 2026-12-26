//! `tauri.<platform>.conf.json` replaces the whole window of
//! `tauri.conf.json`, so the two have to be kept equal by hand.

use serde_json::Value;

fn window(config: &str) -> Value {
    let config: Value = serde_json::from_str(config).unwrap();
    config["app"]["windows"][0].clone()
}

/// A see-through window with effects is slow to draw without a GPU, and on
/// Windows and Linux nothing shows through anyway.
#[test]
fn only_macos_has_a_window_with_effects() {
    let mut expected = window(include_str!("../tauri.conf.json"));
    assert_eq!(expected["transparent"], true);
    let expected = expected.as_object_mut().unwrap();
    expected.remove("windowEffects").unwrap();
    expected.insert("transparent".to_string(), Value::Bool(false));
    // What stands there before the first page is drawn: `--app-bg` of the
    // dark theme.
    expected.insert("backgroundColor".to_string(), "#1c1815".into());
    for config in [
        include_str!("../tauri.windows.conf.json"),
        include_str!("../tauri.linux.conf.json"),
    ] {
        assert_eq!(window(config).as_object().unwrap(), expected);
    }
}
