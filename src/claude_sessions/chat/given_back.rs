//! What Claude gives back from its queue when a person asks for it: one line
//! in the conversation file for each message.

use super::super::ClaudeHost;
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
