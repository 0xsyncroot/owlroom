//! Answering the questions that Claude asks in its terminal only.

use super::*;
use crate::claude_sessions::NOT_FOUND;
use crate::claude_sessions::question::{HOST_DECIDES, QUESTION_CHANGED, QuestionKind};

const YES: &str = "Yes, I trust this folder";

/// Asks for trust, then does what `script` says. `take N` takes so many
/// bytes of input.
fn asking(script: &str) -> Rig {
    let rows = r"\033[H────────────────────────────────────────\r\n Trust this folder?\r\n\r\n │ /home/mai/shop\r\n\r\n ❯ No, exit\r\n   Yes, I trust this folder\r\n\r\n enter to confirm · esc to cancel";
    Rig::new(&format!(
        "stty raw -echo; take() {{ head -c$1 >> input; }}; printf '{rows}'; {script}"
    ))
}

const DOWN: &str = r"take 3; printf '\033[6;2H \033[7;2H❯'; ";

/// What everybody sees in the list of sessions.
fn asks_for(rig: &Rig) -> Option<String> {
    let waiting = rig.sessions.get(ID)?.waiting?;
    assert_eq!(waiting.reason, WaitReason::Question);
    waiting.detail
}

async fn question(rig: &Rig) -> String {
    let (_, _seen) = rig.open(LOCAL_VIEWER).await;
    until("the question", || rig.sessions.question(ID).is_some()).await;
    until("who needs a person", || asks_for(rig).is_some()).await;
    assert_eq!(asks_for(rig).unwrap(), "Trust this folder?");
    rig.sessions.question(ID).unwrap().id
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mark_goes_to_the_answer_before_enter() {
    let rig = asking(&format!(
        "{DOWN} take 1; printf '\\033[H\\033[J'; exec cat >> input"
    ));
    let id = question(&rig).await;
    let me = Viewer::new(LOCAL_VIEWER, "", "");
    rig.sessions
        .answer_question(ID, &me, &id, YES)
        .await
        .unwrap();
    assert_eq!(read(&rig.file("input")), b"\x1b[B\r");
    until("nobody is needed", || asks_for(&rig).is_none()).await;
    // The second one finds it answered.
    let late = rig.sessions.answer_question(ID, &me, &id, "No, exit").await;
    assert_eq!(late.unwrap_err(), QUESTION_CHANGED);
    assert_eq!(read(&rig.file("input")), b"\x1b[B\r");
    rig.sessions.stop_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_mark_at_the_answer_nothing_is_confirmed() {
    // It doesn't move, it jumps back, another question comes.
    let other = r"take 3; printf '\033[4;4H/home/mai/shed'; exec cat >> input";
    let back = format!("{DOWN} sleep 0.03; printf '\\033[6;2H❯\\033[7;2H '; exec cat >> input");
    for script in ["exec cat >> input", back.as_str(), other] {
        let rig = asking(script);
        let id = question(&rig).await;
        let me = Viewer::new(LOCAL_VIEWER, "", "");
        for option in ["Yes", YES] {
            let sent = rig.sessions.answer_question(ID, &me, &id, option).await;
            assert_eq!(sent.unwrap_err(), QUESTION_CHANGED, "{script}");
        }
        assert!(!read(&rig.file("input")).contains(&b'\r'), "{script}");
        rig.sessions.stop_all().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_host_decides_about_trust() {
    let rig = asking("exec cat >> input");
    let id = question(&rig).await;
    let mai = Viewer::new("c1", "Mai", "BA");
    for option in [YES, "No, exit"] {
        let sent = rig.sessions.answer_question(ID, &mai, &id, option).await;
        assert_eq!(sent.unwrap_err(), HOST_DECIDES);
    }
    // Nor with keys, whatever the size of the screen lets us read.
    let (_, _seen) = rig.open("c1").await;
    for (keys, cols) in [("\x1b[B", 80), ("\r", 80), ("y", 5)] {
        rig.sessions.resize(ID, "c1", cols, 4).unwrap();
        let sent = rig.sessions.write(ID, "c1", keys.as_bytes()).await;
        assert_eq!(sent.unwrap_err(), HOST_DECIDES);
    }
    assert_eq!(read(&rig.file("input")), b"");
    // What a terminal says by itself is no answer.
    rig.sessions.write(ID, "c1", b"\x1b[?1;2c").await.unwrap();
    until("it", || read(&rig.file("input")) == b"\x1b[?1;2c").await;
    rig.sessions.set_shared(ID, false);
    let sent = rig.sessions.answer_question(ID, &mai, &id, YES).await;
    assert_eq!(sent.unwrap_err(), NOT_FOUND);
    assert_eq!(read(&rig.file("input")), b"\x1b[?1;2c");
    rig.sessions.stop_all().await;
}

/// Before it takes prompts. Later, a question comes from what somebody typed.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_nobody_knows_is_the_hosts_as_well() {
    let ask = r"\033[H\033[J────────────────────\r\n Use the server?\r\n\r\n ❯ Yes\r\n   No\r\n\r\n enter to confirm";
    let box_ = r"\033[H\033[J────────\r\n❯ \r\n────────";
    let rig = Rig::new(&format!(
        "stty raw -echo; printf '{ask}'; until [ -e go ]; do sleep 0.02; done; printf '{box_}'; \
         until [ -e again ]; do sleep 0.02; done; printf '{ask}'; exec cat >> input"
    ));
    let (_, _seen) = rig.open("c1").await;
    let mai = Viewer::new("c1", "Mai", "BA");
    let answer = async || {
        until("the question", || rig.sessions.question(ID).is_some()).await;
        let question = rig.sessions.question(ID).unwrap();
        assert_eq!(question.kind, QuestionKind::Other);
        let sent = rig.sessions.answer_question(ID, &mai, &question.id, "Yes");
        sent.await
    };
    assert_eq!(answer().await.unwrap_err(), HOST_DECIDES);
    let sent = rig.sessions.write(ID, "c1", b"\r").await;
    assert_eq!(sent.unwrap_err(), HOST_DECIDES);
    std::fs::write(rig.file("go"), "").unwrap();
    until("the box", || rig.sessions.hub.has_begun(ID)).await;
    std::fs::write(rig.file("again"), "").unwrap();
    answer().await.unwrap();
    assert_eq!(read(&rig.file("input")), b"\r");
    rig.sessions.stop_all().await;
}

/// Its text would be typed into the question.
#[tokio::test(flavor = "multi_thread")]
async fn no_message_goes_into_a_question_at_the_start() {
    // It takes pastes already, and its hooks are off.
    let rig = asking("printf '\\033[?2004h'; exec cat >> input");
    question(&rig).await;
    let me = Viewer::new(LOCAL_VIEWER, "", "");
    let sent = rig.sessions.send_prompt(ID, "do it", me).await;
    assert_eq!(sent.unwrap_err(), WAITING_FOR_ANSWER);
    assert_eq!(read(&rig.file("input")), b"");
    rig.sessions.stop_all().await;
}
