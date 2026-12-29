//! Hands a session from one agent to the next.

use std::sync::Arc;

use serde::Serialize;

use super::super::chat::Limit;
use super::super::manager::ClaudeSessions;
use super::super::offers::ModelChoice;
use super::super::overview::TaskStatus;
use super::super::{ActivityState, ClaudeHost, Moment, NOT_FOUND};
use super::SessionAgent;
use crate::db::Database;

/// Something would be lost: ask the person first. What it is follows after a
/// colon, see [`Busy`].
pub const BUSY: &str = "AGENT_IS_BUSY";
/// A lead steers other sessions with tools that only Claude has.
pub const LEADS: &str = "AGENT_LEADS_SESSIONS";
/// An agent that named no time is asked again after so long.
const ASK_AGAIN_MS: i64 = 60 * 60 * 1000;

/// What the agent of a session has not finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Busy {
    Working,
    /// It waits for an answer of a person.
    Asking,
    /// Its turn is over, and something still runs in the background.
    Background,
}

impl Busy {
    fn error(self) -> String {
        let what = match self {
            Self::Working => "working",
            Self::Asking => "asking",
            Self::Background => "background",
        };
        format!("{BUSY}:{what}")
    }
}

/// One agent that a session can go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentChoice {
    pub agent: SessionAgent,
    pub is_current: bool,
    pub installed: bool,
    /// Why not: [`LEADS`], [`LIMITED`](super::launch::LIMITED) or
    /// [`UNTRUSTED`](super::launch::UNTRUSTED).
    pub blocked: Option<&'static str>,
    /// It said that its usage limit is reached, in whichever session.
    pub limited: bool,
    pub limited_until_ms: Option<i64>,
}

/// Which agents a session can go to. `blocked` is why it has to stay with
/// Claude.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionAgents {
    pub agents: Vec<AgentChoice>,
    /// The session went from Claude at its usage limit, which ends then.
    pub claude_is_back_ms: Option<i64>,
}

impl SessionAgents {
    /// May block.
    pub fn read(
        db: &Database,
        id: &str,
        installed: impl Fn(SessionAgent) -> bool,
        blocked: Option<&'static str>,
    ) -> Result<Self, String> {
        let current = SessionAgent::of(db, id)?;
        let now = Moment::now().ms as i64;
        let choice = |agent: SessionAgent| {
            let limit = db.agent_limit(agent.id()).map_err(|e| e.to_string())?;
            let limit = limit.filter(|(at, until)| until.unwrap_or(at + ASK_AGAIN_MS) > now);
            Ok(AgentChoice {
                agent,
                is_current: agent == current,
                installed: installed(agent),
                blocked: blocked.filter(|_| !agent.is_claude()),
                limited: limit.is_some(),
                limited_until_ms: limit.and_then(|(_, until)| until),
            })
        };
        let known = db.session_agents(id).map_err(|e| e.to_string())?;
        let claude = known
            .iter()
            .find(|row| row.agent == SessionAgent::Claude.id());
        Ok(Self {
            agents: SessionAgent::ALL
                .map(choice)
                .into_iter()
                .collect::<Result<_, String>>()?,
            claude_is_back_ms: claude
                .filter(|_| !current.is_claude())
                .and_then(|row| row.limited_until_ms),
        })
    }
}

impl ClaudeSessions {
    /// `to` goes on with the session from its next start on. With `stop_work`
    /// also when that ends something, else it fails with [`BUSY`] then.
    pub async fn switch_agent(
        self: &Arc<Self>,
        id: &str,
        to: SessionAgent,
        stop_work: bool,
    ) -> Result<(), String> {
        let host = self.host().ok_or(NOT_FOUND)?;
        // A second click must not end the one that the first has brought.
        if self.holder(id)? == to {
            return Ok(());
        }
        if !stop_work && let Some(busy) = self.what_it_does(id).await {
            return Err(busy.error());
        }
        // Others may still write to it, and hear why it takes nothing.
        if let (Some(live), Some(running)) = (self.get(id), self.running(id))
            && live.agent.is_claude()
            && !to.is_claude()
        {
            self.keep_before(&live, &running).await;
        }
        // One that is starting ends, too, and nobody starts the old one again.
        self.stop(id).await;
        let _start = self.start_turn(id).await;
        if self.holder(id)? == to {
            return Ok(());
        }
        self.stop(id).await;
        self.is_written_down(id).await;
        let (sessions, id) = (self.clone(), id.to_string());
        let switch = move || {
            let limit = sessions.chats.limit(&*host, &id);
            hand_over(&*host, &id, to, limit.unwrap_or_default())
        };
        let done = tokio::task::spawn_blocking(switch).await;
        done.map_err(|e| e.to_string())?
    }

    /// The session goes on with another model of `agent`, which has it, from
    /// its next start on. Not for Claude, which changes it while it runs.
    /// Fails with [`BUSY`] when the end of this run would lose something.
    pub async fn change_model(
        self: &Arc<Self>,
        id: &str,
        agent: SessionAgent,
        choice: ModelChoice,
    ) -> Result<(), String> {
        let host = self.host().ok_or(NOT_FOUND)?;
        let model = choice.model.ok_or("no model")?;
        let other = || format!("{} no longer has this session", agent.name());
        if agent.is_claude() || self.holder(id)? != agent {
            return Err(other());
        }
        if let Some(busy) = self.what_it_does(id).await {
            return Err(busy.error());
        }
        self.stop(id).await;
        let _start = self.start_turn(id).await;
        self.stop(id).await;
        // What it writes at its end names the model it had.
        self.is_written_down(id).await;
        if self.holder(id)? != agent {
            return Err(other());
        }
        let effort = choice.effort.as_deref();
        host.open_db()?
            .choose_agent_model(id, agent.id(), &model, effort)
            .map_err(|e| e.to_string())
    }

    /// Who has the session, whether it runs or not. Reads the database.
    pub(in super::super) fn holder(&self, id: &str) -> Result<SessionAgent, String> {
        if let Some(live) = self.get(id) {
            return Ok(live.agent);
        }
        SessionAgent::of(&self.host().ok_or(NOT_FOUND)?.open_db()?, id)
    }

    /// `None`: nothing that would be lost.
    async fn what_it_does(self: &Arc<Self>, id: &str) -> Option<Busy> {
        let live = self.get(id)?;
        let asks = live
            .waiting
            .is_some_and(|w| w.reason.needs_answer() && !w.at_start);
        if asks {
            return Some(Busy::Asking);
        }
        if live.state == ActivityState::Running {
            return Some(Busy::Working);
        }
        let seen = self.overview(id).await.unwrap_or_default();
        let runs = |status: &TaskStatus| matches!(status, TaskStatus::Running);
        let any = seen.tasks.iter().any(|task| runs(&task.status));
        any.then_some(Busy::Background)
    }
}

/// May block.
fn hand_over(
    host: &dyn ClaudeHost,
    id: &str,
    to: SessionAgent,
    limit: Option<Limit>,
) -> Result<(), String> {
    let db = host.open_db()?;
    let from = SessionAgent::of(&db, id)?;
    if from == to {
        return Ok(());
    }
    let now = Moment::now().ms as i64;
    // Other models still answer: that says nothing about the next session.
    let limit = limit.filter(|limit| !limit.one_model);
    let at = limit.map(|_| now);
    db.save_agent_limit(id, from.id(), at, limit.and_then(|limit| limit.until_ms))
        // Whoever goes there knows better.
        .and_then(|()| db.save_agent_limit(id, to.id(), None, None))
        .and_then(|()| db.set_session_agent(id, to.id()))
        .map_err(|e| e.to_string())
}
