use serde_json::json;

use super::super::transcript_tests::{Talk, user};
use super::*;

fn points(talk: &Talk) -> Points {
    let file = File::open(&talk.path).unwrap();
    points_in(&file, complete_end(&file).unwrap()).unwrap()
}

fn texts(points: &Points) -> Vec<&str> {
    points.found.iter().map(|point| &*point.text).collect()
}

/// What the chat shows of `talk` after Claude went back to before `point`.
fn left(talk: &Talk, point: &str) -> Vec<String> {
    let Shown { path, .. } = talk.shown();
    let file = File::open(&talk.path).unwrap();
    let end = complete_end(&file).unwrap();
    let rewound = Rewound::new(path, point, end).unwrap().unwrap();
    let until = rewound.shown.end(end);
    let entries = last_page(&file, until, 50).unwrap().entries;
    let texts = entries.into_iter().filter_map(|entry| match entry.body {
        Body::Prompt { text, .. } | Body::Text { text, .. } => Some(text),
        _ => None,
    });
    texts.collect()
}

#[test]
fn it_can_go_back_to_what_people_wrote() {
    let mut talk = Talk::new();
    talk.asks("One");
    talk.says("Pong");
    // It came while Claude worked, so Claude's list doesn't have it.
    talk.add(json!({"type": "attachment", "attachment":
                    {"type": "queued_command", "prompt": "Wait", "commandMode": "prompt"}}));
    talk.asks("Two");
    talk.says("Pong");
    assert_eq!(texts(&points(&talk)), ["Two", "One"]);
}

#[test]
fn nothing_from_before_it_was_compacted_is_offered() {
    let mut talk = Talk::new();
    talk.asks("One");
    talk.says("Pong");
    talk.add(json!({"type": "system", "subtype": "compact_boundary", "content": "Compacted"}));
    talk.asks("Two");
    assert_eq!(texts(&points(&talk)), ["Two"]);
}

#[test]
fn only_so_many_are_offered() {
    let mut talk = Talk::new();
    for n in 0..MAX_POINTS + 1 {
        talk.asks(&format!("Question {n}"));
        talk.says("Pong");
    }
    let points = points(&talk);
    assert_eq!(points.found.len(), MAX_POINTS);
    assert!(points.has_more);
    assert_eq!(points.found[0].text, format!("Question {MAX_POINTS}"));
}

#[test]
fn the_chat_ends_before_the_message() {
    let mut talk = Talk::new();
    talk.asks("One");
    let pong = talk.says("Pong");
    talk.asks("Two");
    talk.says("Peng");
    // Claude had gone back once already.
    talk.after(Some(pong), user(json!("Three")));
    talk.says("Ping");
    let points = points(&talk);
    assert_eq!(texts(&points), ["Three", "One"]);
    assert_eq!(left(&talk, &points.found[0].id), ["One", "Pong"]);
    assert_eq!(left(&talk, &points.found[1].id), [""; 0]);
}

#[test]
fn it_is_over_when_the_talk_goes_on() {
    let mut talk = Talk::new();
    talk.asks("One");
    let pong = talk.says("Pong");
    talk.asks("Two");
    talk.says("Peng");
    let end = std::fs::metadata(&talk.path).unwrap().len();
    let point = &points(&talk).found[0].id;
    let mut rewound = Rewound::new(talk.shown().path, point, end)
        .unwrap()
        .unwrap();
    assert!(!rewound.is_over());
    // What Claude keeps for itself says nothing.
    talk.raw(b"{\"type\":\"last-prompt\",\"lastPrompt\":\"Two\"}\n");
    assert!(!rewound.is_over());
    talk.after(Some(pong), user(json!("Three")));
    assert!(rewound.is_over());
}
