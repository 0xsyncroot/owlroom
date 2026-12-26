//! What Claude gives back from its queue when a person asks for it: one line
//! in the conversation file for each message.

use super::super::ClaudeHost;
use super::follow::Follower;
use super::row::{QueueChange, parse_queue};
use super::state::Chats;
use super::tail::Tail;

pub(in super::super) struct GivenBack(Tail);

impl Chats {
    /// Everything from now on. May block.
    pub(in super::super) fn given_back(
        &self,
        host: &dyn ClaudeHost,
        id: &str,
    ) -> Result<GivenBack, String> {
        let shown = self.of(id).shown(host)?;
        let shown = shown.ok_or("This session has no conversation yet")?;
        let tail = Tail::near_end(shown, 0).map_err(|e| e.to_string())?;
        Ok(GivenBack(tail))
    }
}

impl Chats {
    /// Whether anything is in the queue of the Claude that runs now, also when
    /// nobody has the chat open. May block.
    pub(in super::super) fn something_waits(&self, host: &dyn ClaudeHost, id: &str) -> bool {
        let look = || {
            let chat = self.get(id)?;
            let since_ms = chat.runs_since_ms()?;
            let shown = chat.shown(host).ok()??;
            let (follower, _) = Follower::start(shown, 1).ok()?;
            Some(follower.queue.holds_any(since_ms))
        };
        look().unwrap_or(false)
    }
}

impl GivenBack {
    /// Those that are new, the oldest first. May block.
    pub(in super::super) fn look(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        // On a failure there is nothing new, and whoever waits gives up.
        let _ = self.0.read(|_, line| {
            if let super::lines::Line::Text(_, bytes) = line
                && let Some(QueueChange::Back(raw)) = parse_queue(bytes)
            {
                all.push(raw);
            }
        });
        all
    }
}
