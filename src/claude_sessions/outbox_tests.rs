//! Messages that can't go in right now, and those behind them.

use tokio::task::JoinHandle;

use super::*;
use crate::claude_sessions::chat::Held;
use crate::claude_sessions::prompt::ENDED;

type Sent = JoinHandle<Result<(), String>>;

async fn end_of(sent: Sent) -> Result<(), String> {
    let end = tokio::time::timeout(Duration::from_secs(20), sent).await;
    end.expect("it waits on").unwrap()
}

impl Room {
    pub(super) fn deliver(&self, who: &Viewer, text: &str) -> Sent {
        let (sessions, id, who) = (self.rig.sessions.clone(), self.id.clone(), who.clone());
        let prompt = text.into();
        tokio::spawn(async move { sessions.deliver(&id, prompt, who).await })
    }

    /// Until this waits, as everybody sees it.
    pub(super) async fn waits(&self, wanted: &[(&str, Held)]) {
        let waits = || {
            let coming = self.rig.sessions.chats.coming(&self.id);
            let held = coming.into_iter().map(|one| Some((one.text, one.held?)));
            held.collect::<Option<Vec<_>>>().unwrap_or_default()
        };
        let wanted: Vec<_> = (wanted.iter())
            .map(|(text, why)| (text.to_string(), *why))
            .collect();
        until(&format!("{wanted:?}"), || waits() == wanted).await;
    }

    fn box_has(&self, text: &str) {
        let mut busy = lock(&self.busy);
        busy.text = text.to_string();
        busy.draws();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_go_in_waits_and_keeps_its_order() {
    let room = Room::new().await;
    let (mai, binh) = (&room.mai, &room.binh);
    room.box_has("old words");
    let first = room.deliver(mai, "First");
    room.waits(&[("First", Held::Typing)]).await;
    let second = room.deliver(binh, "Second");
    room.waits(&[("First", Held::Typing), ("Second", Held::Turn)])
        .await;
    // It is no part of the conversation, but it waits like the others.
    let command = room.deliver(mai, "/compact");
    let all = [
        ("First", Held::Typing),
        ("Second", Held::Turn),
        ("/compact", Held::Turn),
    ];
    room.waits(&all).await;

    assert_eq!(room.take_back("First", binh).await.unwrap_err(), NOT_YOURS);
    let taken = room.take_back("Second", binh).await.unwrap();
    assert_eq!((&*taken.text, taken.not_sent.len()), ("Second", 0));
    room.waits(&[("First", Held::Typing), ("/compact", Held::Turn)])
        .await;
    assert!(lock(&room.busy).queue.is_empty());

    room.box_has("");
    for sent in [first, second, command] {
        end_of(sent).await.unwrap();
    }
    assert_eq!(lock(&room.busy).queue, ["First", "/compact"]);
    room.waits(&[]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_of_claude_only_delays_a_message() {
    let room = Room::new().await;
    let asks = json!({"event": "PermissionRequest", "reason": "question",
                      "claude_session_id": "one"});
    room.claude.note(asks.clone()).await;
    let waits = || room.rig.sessions.hub.waiting(&room.id).unwrap().1;
    until("the question", || waits().is_some()).await;
    let sent = room.deliver(&room.mai, "Then go on");
    room.waits(&[("Then go on", Held::Question)]).await;
    let answered = json!({"event": "PostToolUse", "reason": "question",
                          "claude_session_id": "one"});
    room.claude.note(answered).await;
    end_of(sent).await.unwrap();
    assert_eq!(lock(&room.busy).queue, ["Then go on"]);

    // It comes back once Claude is gone, and starts no new one.
    room.claude.note(asks).await;
    until("the question", || waits().is_some()).await;
    let sent = room.deliver(&room.mai, "Too late");
    room.waits(&[("Too late", Held::Question)]).await;
    room.rig.sessions.stop(&room.id).await;
    assert_eq!(end_of(sent).await.unwrap_err(), ENDED);
    assert!(room.rig.sessions.running(&room.id).is_none());
    room.waits(&[]).await;
}

/// It stood still between the text and Enter, and read both later.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_claude_reads_late_goes_in_once() {
    let room = Room::new().await;
    lock(&room.busy).stops_at_enter = true;
    let sent = room.deliver(&room.mai, "Late");
    room.waits(&[("Late", Held::Busy)]).await;
    lock(&room.busy).stops_at_enter = false;
    end_of(sent).await.unwrap();
    room.send(&room.mai, "Next").await;
    assert_eq!(lock(&room.busy).queue, ["Late", "Next"]);
}
