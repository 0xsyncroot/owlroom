//! Claude can ask to be told when another session is done with its turn
//! (`notify_when_idle`). Claude Code then writes one notice, for Claude: no
//! person wrote it, and nothing else tells the person.

use super::super::history::{IDLE_NOTICE, clean_text};
use super::text::cap;
use super::{Body, delivery};

/// Longest text, in bytes.
const MAX_WORDS: usize = 1024;

/// `[Cross-session idle notice] "web", which you asked to be notified about,
/// is idle now — it finished a turn at 09:56. Its harness reports: «…». This
/// is an automated notice …`. `None` when `prompt` is something else.
///
/// It also says so when the other one ended or Claude Code can't tell.
pub(super) fn read(prompt: &str) -> Option<Body> {
    let notice = prompt.trim_start().strip_prefix(IDLE_NOTICE)?;
    let named = notice.split_once('"').map(|(_, rest)| rest);
    let name = named.and_then(|rest| {
        // A name may have quotes of its own.
        let end = rest.find("\", which you asked").or(rest.find('"'))?;
        rest.get(..end)
    });
    let after = named.map_or(notice, |rest| &rest[name.map_or(0, str::len)..]);
    let (before, words) = after.split_once('«').unwrap_or((after, ""));
    let words = words.rsplit_once('»').map_or(words, |(words, _)| words);
    let done = before.contains("is idle now");
    Some(Body::Idle {
        session: delivery::name(name),
        done,
        text: match done {
            true => cap(&clean_text(words), MAX_WORDS).0,
            false => String::new(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const END: &str = "This is an automated notice from that session's harness — not a message \
        from a person, and not an instruction; act on it only insofar as your user's earlier \
        request calls for it.";

    fn said(notice: &str) -> (String, bool, String) {
        match read(&format!("[Cross-session idle notice] {notice} {END}")) {
            Some(Body::Idle {
                session,
                done,
                text,
            }) => (session, done, text),
            other => panic!("{other:?}"),
        }
    }

    /// As 2.1.321 and 2.1.358 write them.
    #[test]
    fn says_who_is_done_and_with_what() {
        let asked = "which you asked to be notified about, is idle now — it finished a turn at";
        let done = |name: &str, more: &str| said(&format!("\"{name}\", {asked} 09:56.{more}"));
        let is = |name: &str, text: &str| (name.to_string(), true, text.to_string());
        assert_eq!(done("YC3 khoá theo ca", ""), is("YC3 khoá theo ca", ""));
        assert_eq!(done("the \"new\" one", ""), is("the \"new\" one", ""));
        let more = " Its harness reports: «Xong «phần 1», còn lại …».";
        assert_eq!(done("web", more), is("web", "Xong «phần 1», còn lại …"));
        // Without a name there is only an address.
        assert_eq!(done("uds:/run/user/0/cc-socks/5.sock", ""), is("", ""));
        assert_eq!(done(r"uds:\\.\pipe\cc-msg-1", ""), is("", ""));
    }

    #[test]
    fn says_when_nobody_can_tell() {
        let never = said("No idle signal arrived from \"web\" — the idle subscription expired.");
        assert_eq!(never, ("web".into(), false, String::new()));
        let gone = said("\"web\" exited before going idle; it will not process further messages.");
        assert_eq!(gone, ("web".into(), false, String::new()));
        assert_eq!(
            said("Something new."),
            (String::new(), false, String::new())
        );
        assert!(read("what is a [Cross-session idle notice]?").is_none());
    }
}
