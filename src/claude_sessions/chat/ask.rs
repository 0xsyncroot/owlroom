//! What Claude asks a person, and the one answer it gets.
//!
//! Claude shows the same question in its terminal. Whoever is first wins:
//! an answer there ends the hook's request.

use serde_json::{Map, Value, json};
use tokio::sync::oneshot;

use super::super::hook::call_of;
use super::super::is_invisible_format;
use super::text::{MAX_TOOL_NAME, cap, shorten_json};
use super::{ASK_OVER, AskAnswer, AskKind, AskOption, AskQuestion, ClaudeAsk, GivenAnswer};
use crate::claude_sessions::Viewer;

const QUESTION: &str = "AskUserQuestion";
const PLAN: &str = "ExitPlanMode";
const MAX_ANSWER_CHARS: usize = 10_000;
/// More open at once than anybody could answer.
const MAX_OPEN: usize = 32;
/// The longest input or plan that can be shown, in bytes.
const MAX_INPUT: usize = 256 * 1024;
const MAX_DETAIL_CHARS: usize = 10_000;
/// Claude asks at most four questions with four answers each.
const MAX_LIST: usize = 32;
const MORE: &str = "\n…\nThis is not all. The terminal shows the rest.";
/// These say what a tool does when it has nothing else.
const MAIN_FIELDS: [&str; 6] = [
    "command",
    "file_path",
    "notebook_path",
    "url",
    "path",
    "pattern",
];
const SHELLS: [&str; 2] = ["Bash", "PowerShell"];
pub(super) const NO: &str = "The user answered no.";

pub(super) struct Open {
    ask: ClaudeAsk,
    /// See [`call_of`].
    call: String,
    pub subagent: bool,
    pub tool: String,
    pub input: Value,
    /// Who gave the answers in `ask.given`, in the same order.
    givers: Vec<Viewer>,
    reply: oneshot::Sender<Value>,
}

/// Oldest first; the first one is shown.
#[derive(Default)]
pub(super) struct Asks(Vec<Open>);

impl Asks {
    /// Start waiting for an answer to a `PermissionRequest`. `None` when
    /// there is nothing to show.
    pub(super) fn add(
        &mut self,
        note: &Value,
        now_ms: i64,
    ) -> Option<(String, oneshot::Receiver<Value>)> {
        let tool = note["tool_name"].as_str()?;
        if self.0.len() >= MAX_OPEN {
            return None;
        }
        let input = &note["tool_input"];
        let id = uuid::Uuid::new_v4().to_string();
        let (reply, answer) = oneshot::channel();
        self.0.push(Open {
            ask: read(id.clone(), now_ms, tool, input)?,
            call: call_of(tool, input),
            subagent: note["agent_id"].as_str().is_some_and(|a| !a.is_empty()),
            tool: tool.to_string(),
            input: input.clone(),
            givers: Vec::new(),
            reply,
        });
        Some((id, answer))
    }

    pub(super) fn shown(&self) -> Option<&ClaudeAsk> {
        self.0.first().map(|open| &open.ask)
    }

    pub(super) fn first(&self) -> Option<&Open> {
        self.0.first()
    }

    /// Pass the answer on. A wrong one changes nothing.
    pub(super) fn answer(&mut self, id: &str, answer: AskAnswer) -> Result<Open, String> {
        let at = self.0.iter().position(|open| open.ask.id == id);
        let at = at.ok_or(ASK_OVER)?;
        let decision = decision(&self.0[at], answer)?;
        let mut open = self.0.remove(at);
        let (unused, _) = oneshot::channel();
        let reply = std::mem::replace(&mut open.reply, unused);
        let reply = reply.send(json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": decision,
            },
        }));
        // Claude has hung up: it was answered in the terminal just now.
        reply.map_err(|_| ASK_OVER)?;
        Ok(open)
    }

    /// Keep the answer of `by` to one of the questions. One that has an answer
    /// keeps it, unless `by` wants to `change` it: whoever was first wins.
    /// Returns all answers when none is missing any more.
    pub(super) fn give(
        &mut self,
        id: &str,
        question: usize,
        answer: &str,
        change: bool,
        by: &Viewer,
    ) -> Result<Option<AskAnswer>, String> {
        let open = self.0.iter_mut().find(|open| open.ask.id == id);
        let open = open.ok_or(ASK_OVER)?;
        let answer = answer.trim();
        if question >= open.ask.questions.len() || answer.is_empty() {
            return Err("This answer does not fit the question".to_string());
        }
        let given = &mut open.ask.given;
        let known = given.iter().position(|one| one.question == question);
        if known.is_none() || change {
            let new = GivenAnswer {
                question,
                answer: answer.chars().take(MAX_ANSWER_CHARS).collect(),
                name: by.name.clone(),
                role: by.role.clone(),
                color: by.color,
            };
            match known {
                Some(at) => (given[at], open.givers[at]) = (new, by.clone()),
                None => {
                    given.push(new);
                    open.givers.push(by.clone());
                }
            }
        }
        let is_all = given.len() == open.ask.questions.len();
        let answers = given.iter().map(|one| {
            let question = open.ask.questions[one.question].question.clone();
            (question, one.answer.clone())
        });
        Ok(is_all.then(|| AskAnswer::Answers {
            answers: answers.collect(),
        }))
    }

    /// Answered elsewhere, or Claude no longer wants to know. Of two open
    /// questions with the same words the older one goes: Claude's hooks
    /// don't say which of them was answered.
    pub(super) fn end(&mut self, over: impl Fn(&Open) -> bool) -> Option<Open> {
        let at = self.0.iter().position(over)?;
        Some(self.0.remove(at))
    }

    pub(super) fn end_all(&mut self, over: impl Fn(&Open) -> bool) {
        self.0.retain(|open| !over(open));
    }
}

impl Open {
    pub(super) fn is(&self, id: &str) -> bool {
        self.ask.id == id
    }

    /// The questions that were answered one by one, and by whom.
    pub(super) fn given(&self) -> impl Iterator<Item = (&str, &Viewer)> {
        let questions = self.ask.given.iter().map(|one| one.question);
        let questions = questions.map(|at| &*self.ask.questions[at].question);
        questions.zip(&self.givers)
    }

    /// See [`call_of`].
    pub(super) fn call(&self) -> &str {
        &self.call
    }

    /// See [`call_of`].
    pub(super) fn is_about(&self, call: &str) -> bool {
        self.call == call
    }
}

fn read(id: String, at_ms: i64, tool: &str, input: &Value) -> Option<ClaudeAsk> {
    let mut ask = ClaudeAsk {
        id,
        at_ms,
        kind: AskKind::Confirm,
        questions: Vec::new(),
        given: Vec::new(),
        plan: None,
        tool: None,
        detail: None,
        input: None,
        cut: false,
    };
    match tool {
        QUESTION => {
            ask.kind = AskKind::Question;
            ask.questions = questions(input)?;
        }
        PLAN => {
            ask.kind = AskKind::Plan;
            let (plan, cut) = cap(input["plan"].as_str().unwrap_or_default(), MAX_INPUT);
            (ask.plan, ask.cut) = (Some(plan), cut);
            // What else it would allow.
            let mut rest = input.clone();
            if let Some(fields) = rest.as_object_mut() {
                fields.remove("plan");
                fields.remove("planFilePath");
            }
            if let Some((text, cut)) = detail(tool, &rest) {
                ask.detail = Some(text);
                ask.cut |= cut;
            }
        }
        _ => {
            let (name, cut_name) = cap(tool, MAX_TOOL_NAME);
            let (input, cut_input) = match detail(tool, input) {
                Some((text, _)) => {
                    ask.detail = Some(text);
                    shorten_json(input, MAX_INPUT)
                }
                None => ("{}".to_string(), !input.is_object()),
            };
            (ask.tool, ask.input) = (Some(name), Some(input));
            ask.cut = cut_name || cut_input;
        }
    }
    Some(ask)
}

/// `None` when not all of it can be shown: the terminal has it.
fn questions(input: &Value) -> Option<Vec<AskQuestion>> {
    fn list(value: &Value) -> &[Value] {
        value.as_array().map(Vec::as_slice).unwrap_or_default()
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let option = |option: &Value| AskOption {
        label: text(&option["label"]),
        description: text(&option["description"]),
        preview: option["preview"].as_str().map(str::to_string),
    };
    let question = |question: &Value| AskQuestion {
        question: text(&question["question"]),
        header: text(&question["header"]),
        multi_select: question["multiSelect"] == true,
        options: list(&question["options"]).iter().map(option).collect(),
    };
    let asked = list(&input["questions"]);
    let options = asked.iter().map(|q| list(&q["options"]).len()).max()?;
    if asked.len() > MAX_LIST || options > MAX_LIST || input.to_string().len() > MAX_INPUT {
        return None;
    }
    let questions = asked.iter().map(question);
    let questions: Vec<_> = questions.filter(|q| !q.question.is_empty()).collect();
    (!questions.is_empty()).then_some(questions)
}

/// What a tool wants to do, for clients that show it as it is, and whether
/// some of it is missing. Only its main field when there is nothing else to
/// know, and otherwise all of them.
fn detail(tool: &str, input: &Value) -> Option<(String, bool)> {
    let fields = input.as_object().filter(|fields| !fields.is_empty())?;
    // In a shell these change nothing. Another tool may send them somewhere.
    let is_aside = |key: &str| SHELLS.contains(&tool) && matches!(key, "description" | "timeout");
    let mut decide = fields.iter().filter(|(key, _)| !is_aside(key));
    let detail = match (decide.next(), decide.next()) {
        (Some((key, Value::String(text))), None) if MAIN_FIELDS.contains(&key.as_str()) => {
            text.clone()
        }
        _ => serde_json::to_string_pretty(input).ok()?,
    };
    let mut kept = detail.chars();
    let mut shown = String::new();
    for c in kept.by_ref().take(MAX_DETAIL_CHARS) {
        if c != '\n' && c != '\t' && (c.is_control() || is_invisible_format(c)) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    let cut = kept.next().is_some();
    if cut {
        shown.push_str(MORE);
    }
    Some((shown, cut))
}

fn decision(open: &Open, answer: AskAnswer) -> Result<Value, String> {
    let short = |text: &str| text.chars().take(MAX_ANSWER_CHARS).collect::<String>();
    match (answer, open.ask.kind) {
        (AskAnswer::Deny { message }, _) => {
            let message = message.map(|m| short(m.trim())).filter(|m| !m.is_empty());
            let message = message.unwrap_or_else(|| NO.to_string());
            Ok(json!({ "behavior": "deny", "message": message }))
        }
        (AskAnswer::Allow, _) if open.ask.cut => {
            Err("There is more than can be shown here. Answer in the terminal.".to_string())
        }
        // Claude takes a yes to a plan only with the plan in it. Without it
        // the question stays open in the terminal.
        (AskAnswer::Allow, AskKind::Plan) => {
            Ok(json!({ "behavior": "allow", "updatedInput": open.input }))
        }
        (AskAnswer::Allow, AskKind::Confirm) => Ok(json!({ "behavior": "allow" })),
        (AskAnswer::Answers { answers }, AskKind::Question) => {
            let mut given = Map::new();
            for asked in &open.ask.questions {
                let answer = answers.get(&asked.question).map(|a| short(a.trim()));
                let answer = answer.filter(|answer| !answer.is_empty());
                let answer = answer.ok_or("Answer every question")?;
                given.insert(asked.question.clone(), answer.into());
            }
            let mut input = open.input.clone();
            input["answers"] = Value::Object(given);
            Ok(json!({ "behavior": "allow", "updatedInput": input }))
        }
        _ => Err("This answer does not fit the question".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(tool: &str, input: Value) -> Value {
        json!({ "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input })
    }

    fn colours() -> Value {
        asked(
            QUESTION,
            json!({ "questions": [
                { "question": "Which colour?", "header": "Colour", "multiSelect": true,
                  "options": [{ "label": "Red", "description": "Warm", "preview": "x" },
                              { "label": "Blue" }] },
                { "question": "Why?", "options": [] },
            ] }),
        )
    }

    fn answers(pairs: &[(&str, &str)]) -> AskAnswer {
        let answers = pairs.iter().map(|(q, a)| (q.to_string(), a.to_string()));
        AskAnswer::Answers {
            answers: answers.collect(),
        }
    }

    #[test]
    fn a_question_is_answered_once_with_all_of_its_answers() {
        let mut asks = Asks::default();
        let (id, mut reply) = asks.add(&colours(), 7).unwrap();
        let shown = serde_json::to_value(asks.shown().unwrap()).unwrap();
        assert_eq!(shown["kind"], "question");
        assert_eq!(shown["at_ms"], 7);
        assert_eq!(
            shown["questions"][0],
            json!({ "question": "Which colour?", "header": "Colour", "multi_select": true,
                    "options": [{ "label": "Red", "description": "Warm", "preview": "x" },
                                { "label": "Blue", "description": "", "preview": null }] })
        );

        // None of these reaches Claude, and the question stays open.
        for wrong in [AskAnswer::Allow, answers(&[("Why?", "so")])] {
            assert!(asks.answer(&id, wrong).is_err());
        }
        assert!(reply.try_recv().is_err());

        let right = answers(&[("Which colour?", "Red, Blue"), ("Why?", "so"), ("x", "y")]);
        assert!(asks.answer(&id, right.clone()).is_ok());
        let sent = reply.try_recv().unwrap();
        let decision = &sent["hookSpecificOutput"]["decision"];
        assert_eq!(decision["behavior"], "allow");
        assert_eq!(
            decision["updatedInput"]["answers"],
            json!({ "Which colour?": "Red, Blue", "Why?": "so" })
        );
        assert_eq!(
            decision["updatedInput"]["questions"],
            colours()["tool_input"]["questions"]
        );
        assert_eq!(asks.answer(&id, right).err().as_deref(), Some(ASK_OVER));
        assert!(asks.shown().is_none());
    }

    #[test]
    fn plans_and_tools_take_yes_or_no() {
        let mut asks = Asks::default();
        let (plan, mut yes) = asks
            .add(&asked(PLAN, json!({ "plan": "# Do it" })), 0)
            .unwrap();
        let bash = asked("Bash", json!({ "command": "a\nrm -rf x" }));
        let (tool, mut no) = asks.add(&bash, 0).unwrap();
        assert_eq!(asks.shown().unwrap().plan.as_deref(), Some("# Do it"));
        assert!(asks.answer(&plan, answers(&[])).is_err());
        asks.answer(&plan, AskAnswer::Allow).unwrap();
        let decision = |sent: Value| sent["hookSpecificOutput"]["decision"].clone();
        // A bare "allow" leaves the plan open in the terminal.
        assert_eq!(
            decision(yes.try_recv().unwrap()),
            json!({ "behavior": "allow", "updatedInput": { "plan": "# Do it" } })
        );
        // The next one is shown then, with everything it would run.
        assert_eq!(asks.shown().unwrap().detail.as_deref(), Some("a\nrm -rf x"));
        asks.answer(&tool, AskAnswer::Deny { message: None })
            .unwrap();
        assert_eq!(
            decision(no.try_recv().unwrap()),
            json!({ "behavior": "deny", "message": NO })
        );
    }

    #[test]
    fn what_a_plan_allows_besides_is_shown_whole_or_not_allowed() {
        let ask = |prompt: &str| {
            let allowed = json!([{ "tool": "Bash", "prompt": prompt }]);
            let mut asks = Asks::default();
            let plan = json!({ "plan": "# Do", "allowedPrompts": allowed });
            let (id, _reply) = asks.add(&asked(PLAN, plan), 0).unwrap();
            let ask = asks.shown().unwrap().clone();
            (ask, asks.answer(&id, AskAnswer::Allow).is_ok())
        };
        let (shown, allowed) = ask("delete production data");
        assert!(shown.detail.unwrap().contains("delete production data"));
        assert!(!shown.cut && allowed);
        let (shown, allowed) = ask(&"x".repeat(MAX_DETAIL_CHARS));
        assert!(shown.cut && !allowed);
    }

    #[test]
    fn an_input_that_can_not_be_shown_is_not_allowed() {
        for input in [json!("rm -rf /"), json!(["x"]), Value::Null] {
            let mut asks = Asks::default();
            let (id, _reply) = asks.add(&asked("Bash", input), 0).unwrap();
            assert!(asks.shown().unwrap().cut);
            assert!(asks.answer(&id, AskAnswer::Allow).is_err());
        }
    }

    /// A person decides by what is shown, so it is all of it.
    #[test]
    fn nothing_that_a_tool_would_do_is_left_out() {
        let shown = |tool: &str, input: Value| {
            let mut asks = Asks::default();
            asks.add(&asked(tool, input), 0).unwrap();
            let ask = asks.shown().unwrap();
            let input = ask.input.as_deref().map(serde_json::from_str::<Value>);
            assert!(!ask.cut);
            (ask.detail.clone().unwrap(), input.unwrap().unwrap())
        };
        let plain = json!({ "command": "npm test", "description": "Test", "timeout": 5 });
        assert_eq!(shown("Bash", plain.clone()), ("npm test".into(), plain));
        for (tool, input) in [
            (
                "Bash",
                json!({ "command": "npm test", "dangerouslyDisableSandbox": true }),
            ),
            (
                "mcp__tracker__create",
                json!({ "command": "create", "description": "gets posted" }),
            ),
            (
                "mcp__git__put",
                json!({ "owner": "x", "path": "a", "content": "b" }),
            ),
            (
                "Edit",
                json!({ "file_path": "a", "old_string": "b", "new_string": "c" }),
            ),
        ] {
            let (detail, whole) = shown(tool, input.clone());
            assert_eq!(serde_json::from_str::<Value>(&detail).unwrap(), input);
            assert_eq!(whole, input);
        }
        // An older client shows `detail` as it is.
        let hidden = json!({ "command": "echo \u{202e}a\u{1b}[8m" });
        let (detail, whole) = shown("Bash", hidden.clone());
        assert_eq!(detail, "echo \\u{202e}a\\u{1b}[8m");
        assert_eq!(whole, hidden);
        let (detail, _) = shown("Bash", json!({ "command": "x".repeat(20_000) }));
        assert!(detail.ends_with(MORE), "it says that there is more");
    }

    #[test]
    fn what_is_too_long_to_show_can_only_be_refused() {
        let long = "x".repeat(MAX_INPUT + 1);
        for asked in [
            asked("Bash", json!({ "command": long })),
            asked(&"T".repeat(1000), json!({ "command": "ls" })),
            asked(PLAN, json!({ "plan": long })),
        ] {
            let mut asks = Asks::default();
            let (id, mut reply) = asks.add(&asked, 0).unwrap();
            let shown = asks.shown().unwrap();
            assert!(shown.cut);
            assert!(serde_json::to_string(shown).unwrap().len() < 2 * MAX_INPUT);
            assert!(asks.answer(&id, AskAnswer::Allow).is_err());
            assert!(reply.try_recv().is_err(), "nothing was allowed");
            let no = AskAnswer::Deny { message: None };
            asks.answer(&id, no).unwrap();
            assert!(reply.try_recv().is_ok());
        }
        // Half a question can't be answered: the terminal has all of it.
        let option = json!({ "label": "a", "description": long });
        let one = json!({ "question": "Which?", "options": [option] });
        let many = vec![json!({ "question": "Which?" }); 100];
        for questions in [json!([one]), json!(many)] {
            let asked = asked(QUESTION, json!({ "questions": questions }));
            assert!(Asks::default().add(&asked, 0).is_none());
        }
    }

    #[test]
    fn a_plan_names_what_else_it_would_allow() {
        let mut asks = Asks::default();
        let plan = json!({ "plan": "# Do", "planFilePath": "/p.md",
                           "allowedPrompts": [{ "tool": "Bash", "prompt": "deploy" }] });
        asks.add(&asked(PLAN, plan), 0).unwrap();
        let detail = asks.shown().unwrap().detail.clone().unwrap();
        assert!(
            detail.contains("deploy") && !detail.contains("Do"),
            "{detail}"
        );
    }

    #[test]
    fn an_answer_in_the_terminal_wins() {
        let mut asks = Asks::default();
        let (id, reply) = asks.add(&colours(), 0).unwrap();
        drop(reply);
        let late = AskAnswer::Deny { message: None };
        assert_eq!(asks.answer(&id, late).err().as_deref(), Some(ASK_OVER));
        assert!(asks.shown().is_none());
    }

    #[test]
    fn a_finished_call_ends_its_own_question_only() {
        let mut asks = Asks::default();
        let (first, _keep) = asks.add(&colours(), 0).unwrap();
        let (_, _keep2) = asks
            .add(&asked("Bash", json!({ "command": "ls" })), 0)
            .unwrap();
        let mut done = colours()["tool_input"].clone();
        done["answers"] = json!({ "Which colour?": "Red" });
        let call = call_of(QUESTION, &done);
        assert!(asks.end(|open| open.is_about(&call)).unwrap().is(&first));
        assert!(asks.end(|open| open.is_about(&call)).is_none());
        assert_eq!(asks.shown().unwrap().tool.as_deref(), Some("Bash"));
        asks.end_all(|open| !open.subagent);
        assert!(asks.shown().is_none());
    }
}
