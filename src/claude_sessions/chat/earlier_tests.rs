use serde_json::json;

use super::*;

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn projects(&self) -> PathBuf {
        self.0.path().join("config/projects/-w")
    }

    fn saves(&self, id: &str, rows: &[Value]) -> Transcript {
        std::fs::create_dir_all(self.projects()).unwrap();
        let path = self.projects().join(format!("{id}.jsonl"));
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        std::fs::write(&path, text).unwrap();
        Transcript::at(&path)
    }
}

fn says(text: &str) -> Value {
    json!({"type": "user", "uuid": "u1", "parentUuid": null, "entrypoint": "cli",
           "message": {"role": "user", "content": text}})
}

#[test]
fn a_conversation_begins_with_what_a_person_wrote() {
    let folder = Folder::new();
    let hook = json!({"type": "attachment", "uuid": "a1", "entrypoint": "cli",
                      "attachment": {"type": "hook_success", "content": "Hi"}});
    let command = says("<command-name>/model</command-name><command-args>opus</command-args>");
    let first = |rows: &[Value]| first_message(&folder.saves("one", rows));
    assert_eq!(first(&[hook, command, says("Go")]).as_deref(), Some("Go"));
    assert_eq!(first(&[]), None);
    let mut program = says("Name this");
    program["entrypoint"] = json!("sdk-cli");
    assert_eq!(first(&[program]), None);
}

#[test]
fn only_conversations_are_found_in_the_folder() {
    let folder = Folder::new();
    for id in ["4f0c-1", "agent-7", "with space"] {
        folder.saves(id, &[says("Go")]);
    }
    std::fs::create_dir(folder.projects().join("memory.jsonl")).unwrap();
    std::fs::write(folder.projects().join("notes.md"), "-").unwrap();
    let found = saved_in(&folder.projects());
    let ids: Vec<_> = found.iter().map(|(_, id, _)| &**id).collect();
    assert_eq!(ids, ["4f0c-1"]);
    assert!(found[0].0 > 0);
    assert!(saved_in(Path::new("/nowhere/at/all")).is_empty());
}

#[test]
fn a_folder_is_looked_at_once() {
    let folder = Folder::new();
    let config = folder.0.path().join("config");
    let now = folder.saves("one", &[says("Go")]);
    let found = folders_of(Path::new("/w"), &config, Some(&now));
    assert_eq!(found, [folder.projects()]);
}
