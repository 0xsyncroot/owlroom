use super::*;
use crate::pty_frame::tests::recording_channel;
use serde_json::json;

const REMOTE: u64 = 1 << 40;

fn output(text: &str, offset: u64, snapshot: bool) -> Value {
    let mut payload = json!({
        "pty_id": REMOTE,
        "b64": claudette::base64_encode(text.as_bytes()),
        "offset": offset,
    });
    if snapshot {
        payload["snapshot"] = json!(true);
    }
    payload
}

fn begin_open(aliases: &mut PtyAliases) -> Value {
    let mut params = json!({"chat_session_id": "s", "cols": 80, "rows": 24});
    aliases.begin_call("c", OPEN_CLAUDE, &mut params).unwrap();
    params
}

fn finish_open(aliases: &mut PtyAliases, channel: OutputChannel) -> Value {
    let reply = json!({
        "session": {"chat_session_id": "s", "pty_id": REMOTE},
        "reused": true,
        "viewer_id": "v1",
    });
    let (reply, emit) = aliases.finish_call("c", OPEN_CLAUDE, None, Some(channel), reply);
    assert!(emit.is_empty());
    reply
}

fn text(frame: &[u8]) -> (u8, &str) {
    (frame[0], std::str::from_utf8(&frame[9..]).unwrap())
}

#[test]
fn a_remote_session_reaches_the_channel_from_its_snapshot_on() {
    let mut aliases = PtyAliases::default();
    let params = begin_open(&mut aliases);
    assert_eq!(params["encoding"], "base64");
    // Overtakes the response: the tail of an earlier view, then the snapshot.
    for early in [output("old", 3, false), output("screen", 9, true)] {
        assert!(aliases.receive("c", "pty-output", early).is_none());
    }
    let (channel, frames) = recording_channel();
    let reply = finish_open(&mut aliases, channel);
    let alias = reply["session"]["pty_id"].as_u64().unwrap();
    assert!(alias >= REMOTE_PTY_ALIAS_BASE);
    assert_eq!(reply["viewer_id"], "v1");

    assert!(
        aliases
            .receive("c", "pty-output", output("live", 13, false))
            .is_none()
    );
    let mut reset = output("again", 18, true);
    reset["reset"] = json!(true);
    aliases.receive("c", "pty-output", reset);
    let exit = json!({"pty_id": REMOTE, "code": 0});
    // Like a local session's, this exit is not an event.
    assert!(aliases.receive("c", "pty-exit", exit).is_none());

    let frames = frames.lock().unwrap();
    let seen: Vec<_> = frames[..3].iter().map(|f| text(f)).collect();
    assert_eq!(seen, [(1, "screen"), (0, "live"), (2, "again")]);
    assert_eq!(frames[1][1], 13);
    assert_eq!(frames[3], pty_frame::exit(Some(0)));
    assert!(aliases.outputs.is_empty() && aliases.by_alias.is_empty() && aliases.claude.is_empty());
}

#[test]
fn opening_again_replaces_the_earlier_view() {
    let mut aliases = PtyAliases::default();
    let (first, first_frames) = recording_channel();
    begin_open(&mut aliases);
    aliases.receive("c", "pty-output", output("one", 3, true));
    let a = finish_open(&mut aliases, first)["session"]["pty_id"].clone();

    begin_open(&mut aliases);
    let (second, second_frames) = recording_channel();
    let b = finish_open(&mut aliases, second)["session"]["pty_id"].clone();
    assert_ne!(a, b);
    // The response overtook the output: what is left of the first view is
    // dropped, the new snapshot starts the second.
    aliases.receive("c", "pty-output", output("stale", 8, false));
    aliases.receive("c", "pty-output", output("two", 8, true));
    assert_eq!(first_frames.lock().unwrap().len(), 1);
    let frames = second_frames.lock().unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(text(&frames[0]), (1, "two"));
}

#[test]
fn leaving_or_losing_access_ends_the_output() {
    for stop in ["leave", "unshared", "dropped"] {
        let mut aliases = PtyAliases::default();
        begin_open(&mut aliases);
        let (channel, frames) = recording_channel();
        finish_open(&mut aliases, channel);
        match stop {
            "leave" => aliases
                .begin_call("c", LEAVE_CLAUDE, &mut json!({"chat_session_id": "s"}))
                .unwrap(),
            "unshared" => {
                let last = json!({"chat_session_id": "s", "workspace_id": "w", "shared": false});
                assert_eq!(
                    aliases.receive("c", CLAUDE_CHANGED, last.clone()),
                    Some(last)
                );
            }
            _ => aliases.drop_connection("c"),
        }
        assert!(
            aliases
                .receive("c", "pty-output", output("late", 4, true))
                .is_none()
        );
        assert!(frames.lock().unwrap().is_empty(), "{stop}");
        assert!(aliases.outputs.is_empty(), "{stop}");
    }
}

#[test]
fn a_session_carries_this_windows_id_or_none() {
    let mut aliases = PtyAliases::default();
    let list = json!([{"chat_session_id": "s", "pty_id": REMOTE}]);
    let listed = |aliases: &mut PtyAliases| {
        aliases
            .finish_call("c", "list_claude_sessions", None, None, list.clone())
            .0[0]["pty_id"]
            .as_u64()
            .unwrap()
    };
    // Never the remote id: it can equal a local session's.
    assert_eq!(listed(&mut aliases), 0);
    begin_open(&mut aliases);
    let (channel, _frames) = recording_channel();
    let alias = finish_open(&mut aliases, channel)["session"]["pty_id"].as_u64();
    assert_eq!(Some(listed(&mut aliases)), alias);
    let changed = json!({"chat_session_id": "s", "pty_id": REMOTE, "shared": true});
    let changed = aliases.receive("c", CLAUDE_CHANGED, changed).unwrap();
    assert_eq!(changed["pty_id"].as_u64(), alias);
}

/// An older peer sends a shell's output as a number array and no exit code.
#[test]
fn a_shell_of_an_older_peer_uses_the_channel_too() {
    let mut aliases = PtyAliases::default();
    let mut params = json!({"workspace_id": "w"});
    aliases.begin_call("c", "spawn_pty", &mut params).unwrap();
    aliases.receive("c", "pty-output", json!({"pty_id": 3, "data": [104, 105]}));
    let (channel, frames) = recording_channel();
    let (reply, emit) =
        aliases.finish_call("c", "spawn_pty", None, Some(channel), json!({"pty_id": 3}));
    assert!(emit.is_empty());
    aliases.receive("c", "pty-output", json!({"pty_id": 3, "data": [33]}));
    let exit = aliases.receive("c", "pty-exit", json!({"pty_id": 3}));
    assert_eq!(exit, Some(json!({"pty_id": reply["pty_id"]})));
    assert_eq!(
        *frames.lock().unwrap(),
        [
            pty_frame::data(2, b"hi"),
            pty_frame::data(3, b"!"),
            pty_frame::exit(None)
        ]
    );
}

#[test]
fn a_held_snapshot_survives_a_flood() {
    let mut aliases = PtyAliases::default();
    begin_open(&mut aliases);
    aliases.receive("c", "pty-output", output("screen", 6, true));
    for i in 0..MAX_EARLY_EVENTS_AFTER_SNAPSHOT as u64 + 5 {
        aliases.receive("c", "pty-output", output("x", 7 + i, false));
    }
    let (channel, frames) = recording_channel();
    finish_open(&mut aliases, channel);
    let frames = frames.lock().unwrap();
    assert_eq!(text(&frames[0]), (1, "screen"));
    assert_eq!(frames.len(), MAX_EARLY_EVENTS_AFTER_SNAPSHOT);
}
