//! Sending a prompt to Claude: into the terminal of its native session, which
//! is started when nothing runs yet.

use std::future::Future;

use owlroom::agent::FileAttachment;
use owlroom::agent::headless::CLAUDE_HEADLESS_OFF;
use owlroom::claude_sessions::attachments::with_files;
use owlroom::claude_sessions::{ActivityState, LiveSession, Viewer};
use owlroom::db::Database;
use owlroom::factory::orchestration::SessionFactoryInfo;
use tauri::AppHandle;

use crate::claude_host::{LaunchChoice, Limits};
use crate::state::AppState;

tokio::task_local! {
    static SENDER: Viewer;
    /// True when the app itself made them, for whoever it sends.
    static CHOICES_COUNT: bool;
}

/// Run `call`, whose model, effort, plan mode and permission level somebody
/// chose for this prompt: a CLI command or a scheduled task. Other sends
/// carry what the old chat had stored, which Claude's own settings replace.
pub(crate) async fn with_choices<T>(call: impl Future<Output = T>) -> T {
    CHOICES_COUNT.scope(false, call).await
}

/// [`with_choices`] for a prompt the app sends by itself, also when somebody
/// at a paired machine is behind it.
pub(crate) async fn with_app_choices<T>(call: impl Future<Output = T>) -> T {
    CHOICES_COUNT.scope(true, call).await
}

/// A paired machine uses the same entry as the CLI, so it is ruled out here.
fn choices_count() -> bool {
    let apps_own = CHOICES_COUNT.try_with(|apps_own| *apps_own);
    apps_own.is_ok_and(|apps_own| apps_own || remote_sender().is_none())
}

/// Whether a person at a window sends it, here or at a paired machine. They
/// see it wait. A script or a scheduled task is told soon that it can't go in.
fn may_wait() -> bool {
    match CHOICES_COUNT.try_with(|apps_own| *apps_own) {
        Ok(apps_own) => !apps_own && remote_sender().is_some(),
        Err(_) => true,
    }
}

/// Run `call` for someone at a paired machine: prompts it sends are shown as
/// theirs, and need a session that is still shared.
#[cfg_attr(not(feature = "server"), allow(dead_code))]
pub(crate) async fn sent_by<T>(sender: Viewer, call: impl Future<Output = T>) -> T {
    SENDER.scope(sender, call).await
}

/// Who makes this call: someone at a paired machine, or the person here.
pub(super) fn sender(state: &AppState) -> Viewer {
    remote_sender().unwrap_or_else(|| crate::commands::claude_session::local_viewer(state))
}

/// The person at a paired machine who makes this call, if it is one.
pub(crate) fn remote_sender() -> Option<Viewer> {
    SENDER.try_with(Viewer::clone).ok()
}

/// The running Claude of a session.
pub(crate) fn live(state: &AppState, chat_session_id: &str) -> Option<LiveSession> {
    state
        .claude_sessions
        .get(chat_session_id)
        .filter(|session| session.state != ActivityState::Exited)
}

/// What a send asks for. It only counts inside [`with_choices`], and also
/// there a value equal to the app's default is nobody's choice.
pub(super) struct Requested<'a> {
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub plan_mode: Option<bool>,
    pub disable_1m_context: Option<bool>,
    pub permission_level: Option<&'a str>,
}

impl Requested<'_> {
    pub(super) fn choice(&self, db: &Database) -> Result<LaunchChoice, String> {
        if !choices_count() {
            return Ok(LaunchChoice::default());
        }
        let default = |key: &str| db.get_app_setting(key).map_err(|e| e.to_string());
        let chosen = |value: Option<&str>, default: Option<String>| {
            value
                .map(str::trim)
                .filter(|v| !v.is_empty() && Some(*v) != default.as_deref())
                .map(str::to_string)
        };
        let model = chosen(self.model, default("default_model")?);
        Ok(LaunchChoice {
            effort: chosen(self.effort, default("default_effort")?).filter(|e| e != "auto"),
            plan_mode: self.plan_mode == Some(true)
                && default("default_plan_mode")?.as_deref() != Some("true"),
            disable_1m_context: model.is_some() && self.disable_1m_context == Some(true),
            permission_level: self
                .permission_level
                .filter(|level| *level != "full")
                .map(str::to_string),
            model,
            ..Default::default()
        })
    }
}

pub(super) struct NativeSend<'a> {
    pub chat_session_id: &'a str,
    pub content: &'a str,
    pub attachments: &'a [FileAttachment],
    pub choice: LaunchChoice,
    pub factory: &'a SessionFactoryInfo,
    /// Do not announce that the turn finished.
    pub quiet: bool,
}

/// Returns when Claude has the prompt, not when it has answered.
pub(super) async fn send(
    app: &AppHandle,
    state: &AppState,
    send: NativeSend<'_>,
) -> Result<(), String> {
    let id = send.chat_session_id;
    // Factory runs follow the events of a print-mode turn.
    if send.factory.active_run.is_some() || send.factory.reviewer {
        return Err(CLAUDE_HEADLESS_OFF.into());
    }
    let limits = Limits::of(send.factory, &send.choice);
    let runs = live(state, id).is_some();
    let launches = &state.claude_launches;
    launches.choose(id, send.choice, &limits, runs)?;
    launches.set_quiet(id, send.quiet);

    let prompt = {
        let (id, content) = (id.to_string(), send.content.to_string());
        let files = send.attachments.to_vec();
        tokio::task::spawn_blocking(move || with_files(&id, &content, &files))
            .await
            .map_err(|_| "Could not save the attachments".to_string())
            .and_then(|prompt| prompt)
    };
    let sent = match prompt {
        Ok(prompt) => {
            let (sessions, sender) = (&state.claude_sessions, sender(state));
            match may_wait() {
                true => sessions.deliver(id, prompt, sender).await,
                false => sessions.send_with_files(id, prompt, sender).await,
            }
        }
        Err(e) => Err(e),
    };
    launches.withdraw(id);
    if sent.is_err() {
        launches.set_quiet(id, false);
    }
    sent.map_err(|e| crate::missing_cli::handle_err(app, &e).unwrap_or(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn requested<'a>() -> Requested<'a> {
        Requested {
            model: Some("opus"),
            effort: Some("high"),
            plan_mode: Some(true),
            disable_1m_context: Some(true),
            permission_level: Some("full"),
        }
    }

    /// The composer and paired machines send what the old chat had stored.
    #[tokio::test]
    async fn values_of_the_old_chat_are_ignored() {
        let db = Database::open_in_memory().unwrap();
        for permission_level in [Some("full"), Some("readonly"), None] {
            let stored = Requested {
                permission_level,
                ..requested()
            };
            let window = stored.choice(&db).unwrap();
            assert_eq!(window, LaunchChoice::default());
            let mai = Viewer::new("c7", "Mai", "");
            let paired = sent_by(mai, with_choices(async { stored.choice(&db) }));
            assert_eq!(paired.await.unwrap(), LaunchChoice::default());
        }
    }

    #[tokio::test]
    async fn the_apps_defaults_are_not_a_choice() {
        let db = Database::open_in_memory().unwrap();
        db.set_app_setting("default_model", "opus").unwrap();
        db.set_app_setting("default_effort", "high").unwrap();
        db.set_app_setting("default_plan_mode", "true").unwrap();
        let chosen = with_choices(async { requested().choice(&db) }).await;
        assert_eq!(chosen.unwrap(), LaunchChoice::default());
        let auto = Requested {
            effort: Some("auto"),
            model: None,
            ..requested()
        };
        let chosen = with_choices(async { auto.choice(&db) }).await;
        assert_eq!(chosen.unwrap(), LaunchChoice::default());
    }

    #[tokio::test]
    async fn an_explicit_choice_is_kept() {
        let db = Database::open_in_memory().unwrap();
        db.set_app_setting("default_model", "sonnet").unwrap();
        let wanted = Requested {
            permission_level: Some("readonly"),
            ..requested()
        };
        let choice = with_choices(async { wanted.choice(&db) }).await.unwrap();
        assert_eq!(choice.model.as_deref(), Some("opus"));
        assert_eq!(choice.effort.as_deref(), Some("high"));
        assert!(choice.plan_mode && choice.disable_1m_context);
        assert_eq!(choice.permission_level.as_deref(), Some("readonly"));
    }

    #[tokio::test]
    async fn a_paired_machine_sends_under_its_own_name() {
        let sender = || SENDER.try_with(Viewer::clone).ok();
        assert_eq!(sender(), None);
        let mai = Viewer::new("c7", "Mai", "QA");
        assert_eq!(
            sent_by(mai.clone(), async { sender() }).await,
            Some(mai.clone())
        );

        // Only what a person sends waits as long as it takes.
        let waits = async || may_wait();
        assert!(waits().await);
        assert!(sent_by(mai.clone(), waits()).await);
        assert!(!with_choices(waits()).await);
        assert!(!sent_by(mai, with_app_choices(waits())).await);
        assert_eq!(sender(), None);
    }
}
