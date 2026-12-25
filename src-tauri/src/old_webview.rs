//! Unsent messages from before the app was called Owlroom.
//!
//! They are in the web view's own storage, which Windows keeps in a folder
//! named after the app's identifier. That was `com.claudette.app`.

use std::path::Path;

const OLD_IDENTIFIER: &str = "com.claudette.app";
const IDENTIFIER: &str = "com.owlroom.app";
const PROFILE: &str = "EBWebView";
const STORAGE: &str = "Default/Local Storage";

/// Copy that storage before the first web view starts. The old folder stays
/// as it is. Without it only unsent messages are missing, so a failure is
/// logged and the app goes on.
pub fn carry_over(local_app_data: &Path) {
    let profile = local_app_data.join(IDENTIFIER).join(PROFILE);
    let old = local_app_data.join(OLD_IDENTIFIER).join(PROFILE);
    if profile.exists() || !old.join(STORAGE).is_dir() {
        return;
    }
    if let Err(e) = copy(&old.join(STORAGE), &profile.join(STORAGE)) {
        tracing::warn!(
            target: "owlroom::startup",
            error = %e,
            "could not copy unsent messages from the old app folder"
        );
        // Half a storage is worse than none.
        let _ = std::fs::remove_dir_all(&profile);
    }
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "EBWebView/Default/Local Storage/leveldb/000003.log";

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn unsent_messages_come_along_once() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(OLD_IDENTIFIER);
        let new = base.path().join(IDENTIFIER);
        carry_over(base.path());
        assert!(!new.exists());

        write(&old.join(FILE), "draft");
        write(&old.join("EBWebView/Default/Cache/big"), "cache");
        // The picture for notifications can be there first.
        write(&new.join("notice-icon.png"), "png");
        carry_over(base.path());
        let read = || std::fs::read_to_string(new.join(FILE)).unwrap();
        assert_eq!(read(), "draft");
        assert!(!new.join("EBWebView/Default/Cache").exists());

        write(&old.join(FILE), "written later in the old app");
        carry_over(base.path());
        assert_eq!(read(), "draft");
    }

    #[test]
    fn the_identifier_is_the_one_in_the_config() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], IDENTIFIER);
    }
}
