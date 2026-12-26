//! The panel of a side question, which hides the input box from everybody.

use super::*;
use crate::claude_sessions::chat::Held;
use crate::claude_sessions::side_question::SideQuestion;

const THINKS: &str = "  /btw what\r\n\r\n    ✶ Answering…\r\n\r\n  esc to close";
const DONE: &str = "  /btw what\r\n\r\n    That.\r\n\r\n  c to copy · f to fork · esc to close";

impl Room {
    fn shows_panel(&self, panel: &str) {
        let mut busy = lock(&self.busy);
        busy.panel = Some(panel.to_string());
        busy.draws();
    }

    fn has_panel(&self) -> bool {
        lock(&self.busy).panel.is_some()
    }

    /// As the chat shows it.
    async fn side(&self) -> Option<SideQuestion> {
        let (out, _chat) = out_channel();
        let page = (self.rig.sessions).open_chat(&self.id, &self.binh, Default::default(), out);
        page.await.unwrap().current.side
    }

    async fn side_is(&self, what: &str, is_it: impl Fn(&SideQuestion) -> bool) -> SideQuestion {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(side) = self.side().await.filter(&is_it) {
                return side;
            }
            assert!(Instant::now() < deadline, "{what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn puts_away(&self, side: &SideQuestion) {
        let done = (self.rig.sessions).answer_question(&self.id, &self.mai, &side.id, "close");
        done.await.unwrap();
    }

    /// What another session sends goes into Claude's own queue.
    fn gets_a_message(&self) {
        let raw = "<cross-session-message from=\"uds:x\" from-name=\"Web\">\nHi\n</cross-session-message>";
        lock(&self.busy).notes("enqueue", Some(raw));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_goes_in_once_the_side_question_is_answered() {
    let room = Room::new().await;
    room.shows_panel(THINKS);
    let side = room.side_is("it thinks", |side| side.answering).await;
    assert_eq!((&*side.question, &*side.answer), ("what", ""));
    let sent = room.deliver(&room.mai, "Go on");
    room.waits(&[("Go on", Held::Question)]).await;
    assert!(room.has_panel());

    room.shows_panel(DONE);
    sent.await.unwrap().unwrap();
    assert_eq!(lock(&room.busy).queue, ["Go on"]);
    assert!(lock(&room.busy).text.is_empty());
    // Whoever asked can still read the answer, and is done with it then.
    let side = room.side_is("the answer", |side| !side.open).await;
    assert_eq!(side.answer, "That.");
    room.puts_away(&side).await;
    assert_eq!(room.side().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_closes_it_in_the_chat() {
    let room = Room::new().await;
    for panel in [DONE, THINKS] {
        room.shows_panel(panel);
        let side = room.side_is("the panel", |side| side.open).await;
        room.puts_away(&side).await;
        assert!(!room.has_panel());
        assert_eq!(room.side().await, None);
    }
    // Or in the terminal.
    room.shows_panel(DONE);
    room.side_is("the panel", |side| side.open).await;
    lock(&room.busy).panel = None;
    lock(&room.busy).draws();
    let hub = &room.rig.sessions.hub;
    until("it is gone", || {
        hub.side(&room.id, |side| side.now()).flatten().is_none()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_closes_by_itself_when_it_holds_something_up() {
    let room = Room::new().await;
    room.shows_panel(DONE);
    // Somebody may read it in the terminal, and it is in nobody's way.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(room.has_panel());
    room.gets_a_message();
    until("it made way", || !room.has_panel()).await;
    let side = room.side_is("the answer", |side| !side.open).await;
    assert_eq!(side.answer, "That.");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_closes_by_itself_when_nobody_has_the_terminal_open() {
    let room = Room::new().await;
    for who in [&room.mai, &room.binh] {
        room.rig.sessions.leave(&room.id, &who.id);
    }
    room.shows_panel(THINKS);
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert!(room.has_panel(), "Claude still answers");
    // The rest of this one is only there.
    let long = DONE.replace("  c to copy", "  ↑/↓ to scroll · c to copy");
    room.shows_panel(&long);
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert!(room.has_panel(), "it can still be read there");
    room.shows_panel(DONE);
    until("it is closed", || !room.has_panel()).await;
}
