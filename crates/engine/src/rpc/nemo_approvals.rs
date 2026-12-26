//! What Nemo can't do without the person's word. Nemo's request isn't carried out but kept as it is; the person's answer
//! carries out that one request, or drops it.

use serde_json::{Value, json};
use zeron_doc::{MessagePart, MessageRole};
use zeron_proto::bots::When;
use zeron_proto::nemo::{ASKED_PREFIX, Approval, Asking, is_lead_chat, is_nemo_chat};
use zeron_proto::{WakeKind, WakeNotice, agent_messages, delegation as wakes};
use zeron_rpc::{Caller, methods};

use super::*;
use crate::nemo::{Asked, has_short_title, names};

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PushParams {
    pub project_id: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerParams {
    id: String,
    allow: bool,
}

const TELL_EVERY: std::time::Duration = std::time::Duration::from_millis(500);
const TELL_TRIES: usize = 1200;
const FREQUENT_ROUTINE_MINUTES: u32 = 30;

fn failed(error: impl std::fmt::Display) -> RpcError {
    RpcError::Failed(error.to_string())
}

fn asking(what: Asking) -> &'static str {
    match what {
        Asking::Keep => "keep the work of",
        Asking::Discard => "discard the work of",
        Asking::Push => "push",
        Asking::Start => "start",
        Asking::Model => "change the model of",
        Asking::Message => "send a message to",
        Asking::Answer => "answer",
        Asking::Stop => "stop",
        Asking::Rename => "rename",
        Asking::DeleteBot => "delete the Bot",
        Asking::FrequentRoutine => "run a Routine more often than every 30 minutes on",
    }
}

fn frequent_minutes(when: &Value) -> Option<u32> {
    let when = serde_json::from_value::<When>(when.clone()).ok()?;
    when.validate().ok()?;
    match when {
        When::Every { minutes } if minutes < FREQUENT_ROUTINE_MINUTES => Some(minutes),
        _ => None,
    }
}

fn routine_detail(minutes: u32, instruction: &str) -> String {
    let instruction: String = instruction.trim().chars().take(180).collect();
    if instruction.is_empty() {
        format!("Every {minutes} minutes")
    } else {
        format!("Every {minutes} minutes: {instruction}")
    }
}

impl EngineRpc {
    pub(super) fn project(&self, id: &str) -> Result<zeron_proto::Space, RpcError> {
        self.workspace
            .space(id)
            .map_err(failed)?
            .ok_or_else(|| RpcError::BadParams("no such project".into()))
    }

    /// The last thing the person wrote to Nemo: never what Helm or another agent sent there.
    fn persons_request(&self, nemo: &str) -> String {
        let Some(entries) = self
            .doc_host
            .open(nemo)
            .ok()
            .and_then(|handle| handle.doc().read_entries_shared().ok())
        else {
            return String::new();
        };
        entries
            .iter()
            .rev()
            .filter(|e| e.role == MessageRole::User)
            .map(|e| {
                e.parts
                    .iter()
                    .filter_map(|part| match part {
                        MessagePart::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .find(|text| wakes::wake_notice(text).is_none() && agent_messages::agent_message_sender(text).is_none())
            .unwrap_or_default()
    }

    /// The person's own yes or no to an approval, when they said it to Nemo: a plain one, after the task asked, with the
    /// task named by them or by Nemo just before. Whatever sends, publishes, deletes or pays needs their click.
    pub(super) fn persons_word(&self, nemo: &str, task: &str, title: Option<&str>, request: &str) -> Result<Value, RpcError> {
        let read = |chat: &str| {
            let handle = self.doc_host.open(chat).map_err(failed)?;
            handle.doc().read_entries_shared().map_err(failed)
        };
        let asked = read(task)?.iter().rev().flat_map(|e| e.parts.iter()).find_map(|part| match part {
            MessagePart::Input { request_id, questions, record, resolved: false, .. } if request_id == request => {
                Some((questions.clone(), record.as_ref().map_or(i64::MAX, |r| r.asked_at)))
            }
            _ => None,
        });
        let Some((questions, asked_at)) = asked else {
            return Err(failed("The task no longer asks this"));
        };
        if zeron_proto::needs_click(&questions) {
            return Err(failed(
                "This may send, publish or delete something, or doesn't say exactly what it does: a spoken yes isn't enough. \
                 Ask the person to answer it in the task",
            ));
        }
        let text = |entry: &zeron_doc::SessionMessageEntry| {
            let texts = entry.parts.iter().filter_map(|part| match part {
                MessagePart::Text { text, .. } => Some(text.as_str()),
                _ => None,
            });
            texts.collect::<Vec<_>>().join("\n")
        };
        let entries = read(nemo)?;
        let said = entries.iter().rposition(|e| {
            let words = text(e);
            e.role == MessageRole::User
                && wakes::wake_notice(&words).is_none()
                && agent_messages::agent_message_sender(&words).is_none()
        });
        let word = said.filter(|at| entries[*at].created_at > asked_at).and_then(|at| {
            let words = text(&entries[at]);
            let mut before = entries[..at].iter().rev().take_while(|e| e.role == MessageRole::Assistant).map(|e| text(e));
            let command = questions[0].subject.as_ref().map(|s| s.target.as_str()).filter(|c| !c.is_empty());
            let named = names(&words, task, title)
                || has_short_title(&words, title)
                || before.any(|said| {
                    let quoted = command.is_some_and(|c| said.contains(c));
                    names(&said, task, title) || (quoted && has_short_title(&said, title))
                });
            crate::asks::plain_answer(&words).filter(|_| named)
        });
        let Some(yes) = word else {
            return Err(failed(format!(
                "Only the person can answer this. Tell them the task's whole title and, word for word, what it asks: {}. Then end your turn, \
                 and call this again once they have plainly said yes or no",
                wakes::quoted_result(&questions[0].question)
            )));
        };
        let label = if yes { "Yes" } else { "No" };
        Ok(json!([{ "questionId": questions[0].id, "labels": [label] }]))
    }

    /// Whether the question `request` of `task` is its agent asking leave to do something, not a choice to make.
    pub(super) fn asks_leave(&self, task: &str, request: &str) -> bool {
        crate::delegation::is_leave(&self.doc_host, task, request)
    }

    /// For what Nemo asks of the engine, once `agent_gate` has let it through: None goes on, a reply says that the person
    /// is asked instead.
    pub(super) fn nemo_asks(&self, method: &str, params: &Value) -> Result<Option<RpcReply>, RpcError> {
        let Caller::Agent { chat: Some(nemo) } = zeron_rpc::caller() else {
            return Ok(None);
        };
        if !is_nemo_chat(&nemo) {
            return Ok(None);
        }
        let store = self.nemo_settings()?;
        let target = params["chatId"].as_str().unwrap_or_default().to_owned();
        let ask = |what: Asking, target: &str, title: String, detail: Option<String>| -> Result<Option<RpcReply>, RpcError> {
            let approval = Approval {
                id: uuid::Uuid::new_v4().to_string(),
                what,
                target: target.to_owned(),
                title,
                detail,
                asked_at: chrono::Utc::now(),
            };
            let reply = json!({ "commandId": format!("{ASKED_PREFIX}{}", approval.id), "asked": approval });
            store
                .ask(Asked { approval, method: method.to_owned(), params: params.clone() })
                .map_err(failed)?;
            RpcReply::value(&reply).map(Some)
        };
        if method == methods::PUSH_PROJECT {
            let p: PushParams = parse_params(params.clone())?;
            let project = self.project(&p.project_id)?;
            return ask(Asking::Push, &project.id, project.display_name().to_owned(), None);
        }
        if method == methods::DELETE_BOT {
            let bot_id = params["botId"].as_str().unwrap_or_default();
            let bots = self
                .bots
                .as_ref()
                .ok_or_else(|| failed("Bots are unavailable"))?;
            let bot = bots
                .bot(bot_id)
                .ok_or_else(|| RpcError::BadParams("no such Bot".into()))?;
            return ask(Asking::DeleteBot, &bot.id, bot.name, None);
        }
        if method == methods::ADD_ROUTINE {
            if params["enabled"].as_bool() == Some(false) {
                return Ok(None);
            }
            let instruction = params["instruction"].as_str().unwrap_or_default();
            if instruction.trim().is_empty() {
                return Ok(None);
            }
            if let Some(minutes) = frequent_minutes(&params["when"])
                && let Some(bots) = self.bots.as_ref()
                && let Some(bot) = bots.bot(params["botId"].as_str().unwrap_or_default())
            {
                return ask(
                    Asking::FrequentRoutine,
                    &bot.id,
                    bot.name,
                    Some(routine_detail(minutes, instruction)),
                );
            }
        }
        if matches!(method, methods::CHANGE_ROUTINE | methods::SET_ROUTINE_ENABLED) {
            let Some(bots) = self.bots.as_ref() else {
                return Ok(None);
            };
            let routine_id = params["routineId"].as_str().unwrap_or_default();
            let Some(routine) = bots
                .list_routines(None)
                .into_iter()
                .find(|routine| routine.id == routine_id)
            else {
                return Ok(None);
            };
            let instruction = params["instruction"].as_str();
            if instruction.is_some_and(|instruction| instruction.trim().is_empty()) {
                return Ok(None);
            }
            let enabled = params["enabled"].as_bool().unwrap_or(routine.enabled);
            let minutes = if params.get("when").is_some() {
                if !enabled {
                    return Ok(None);
                }
                let Some(minutes) = frequent_minutes(&params["when"]) else {
                    return Ok(None);
                };
                minutes
            } else if params["enabled"].as_bool() == Some(true) && !routine.enabled {
                let Ok(when) = serde_json::to_value(&routine.when) else {
                    return Ok(None);
                };
                let Some(minutes) = frequent_minutes(&when) else {
                    return Ok(None);
                };
                minutes
            } else {
                return Ok(None);
            };
            let Some(bot) = bots.bot(&routine.bot_id) else {
                return Ok(None);
            };
            let instruction = instruction.unwrap_or(&routine.instruction);
            return ask(
                Asking::FrequentRoutine,
                &routine.id,
                bot.name,
                Some(routine_detail(minutes, instruction)),
            );
        }
        if method == methods::CREATE_BOT {
            let name = params["name"].as_str().unwrap_or_default().trim();
            if name.is_empty() {
                return Ok(None);
            }
            let mut frequent = None;
            for routine in params["routines"].as_array().into_iter().flatten() {
                let instruction = routine["instruction"].as_str().unwrap_or_default().trim();
                if instruction.is_empty() {
                    return Ok(None);
                }
                let Ok(when) = serde_json::from_value::<When>(routine["when"].clone()) else {
                    return Ok(None);
                };
                if when.validate().is_err() {
                    return Ok(None);
                }
                if routine["enabled"].as_bool() != Some(false)
                    && frequent.is_none()
                    && let When::Every { minutes } = when
                    && minutes < FREQUENT_ROUTINE_MINUTES
                {
                    frequent = Some((minutes, instruction.to_owned()));
                }
            }
            if let Some((minutes, instruction)) = frequent {
                let target = format!("new-bot:{}", name.to_lowercase());
                return ask(
                    Asking::FrequentRoutine,
                    &target,
                    name.to_owned(),
                    Some(routine_detail(minutes, &instruction)),
                );
            }
        }
        if method == methods::QUEUE_MESSAGE
            && self
                .bots
                .as_ref()
                .is_some_and(|bots| bots.bot_for_chat(&target).is_some())
        {
            return Ok(None);
        }
        let creates = method == methods::MUTATE && params["op"] == "createChat";
        if creates {
            // A new task is new: one of the person's never becomes Nemo's by being created again.
            if target.is_empty() || is_lead_chat(&target) || self.workspace.chat(&target).map_err(failed)?.is_some() {
                return Err(RpcError::BadParams("a new task needs an id of its own".into()));
            }
            store.note_started(&target).map_err(failed)?;
            return Ok(None);
        }
        if !matches!(method, 
            methods::KEEP_TASK | methods::DISCARD_TASK | methods::CONTINUE_TASK | methods::MUTATE | methods::QUEUE_COMMAND | methods::QUEUE_MESSAGE) {
            return Ok(None);
        }
        let Some(task) = self.workspace.chat(&target).map_err(failed)?.filter(|c| !is_lead_chat(&c.id)) else {
            return Err(RpcError::BadParams("no such task".into()));
        };
        let title = task.title.clone().unwrap_or_default();
        match method {
            methods::KEEP_TASK => return ask(Asking::Keep, &target, title, None),
            methods::DISCARD_TASK => return ask(Asking::Discard, &target, title, None),
            _ => {}
        }
        let own = store.started(&target) || names(&self.persons_request(&nemo), &target, task.title.as_deref());
        if method == methods::MUTATE {
            if params["op"] == "setChatConfig" {
                if own {
                    return Ok(None);
                }
                let config = &params["config"];
                let detail = match (config["model"].as_str(), config["reasoning"].as_str()) {
                    (Some(model), Some(effort)) => Some(format!("{model}, {effort} effort")),
                    (Some(model), None) => Some(model.to_owned()),
                    _ => None,
                };
                return ask(Asking::Model, &target, title, detail);
            }
            return if own { Ok(None) } else { ask(Asking::Rename, &target, title, params["title"].as_str().map(str::to_owned)) };
        }
        if method == methods::CONTINUE_TASK {
            if !own {
                return ask(Asking::Message, &target, title, None);
            }
            if params["when"] != "now" || store.takes_on(&target, |task| self.sessions.turn_in_flight(task)) {
                return Ok(None);
            }
            return ask(Asking::Start, &target, title, None);
        }
        if method == methods::QUEUE_MESSAGE {
            let text = params["text"].as_str().unwrap_or_default();
            let words = agent_messages::agent_message_sender(text).map_or(text, |(_, body)| body).to_owned();
            if !own {
                return ask(Asking::Message, &target, title, Some(words));
            }
            if self.sessions.turn_in_flight(&target) || store.takes_on(&target, |task| self.sessions.turn_in_flight(task)) {
                return Ok(None);
            }
            return ask(Asking::Start, &target, title, Some(words));
        }
        let command = &params["command"];
        let kind = command["kind"].as_str().unwrap_or_default();
        match kind {
            "interrupt" if own => Ok(None),
            "interrupt" => ask(Asking::Stop, &target, title, None),
            "respondInput" => {
                if self.asks_leave(&target, command["requestId"].as_str().unwrap_or_default()) {
                    // `agent_gate` put the person's own word in it, or refused.
                    return Ok(None);
                }
                if own {
                    return Ok(None);
                }
                let said: Vec<&str> = command["answers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|a| a["labels"].as_array().into_iter().flatten())
                    .filter_map(Value::as_str)
                    .collect();
                ask(Asking::Answer, &target, title, Some(said.join(", ")))
            }
            _ => {
                let prompt = if kind == "run" { &command["request"]["prompt"] } else { &command["prompt"] };
                let prompt = prompt.as_str().unwrap_or_default();
                let words = agent_messages::agent_message_sender(prompt).map_or(prompt, |(_, body)| body).to_owned();
                if !own {
                    return ask(Asking::Message, &target, title, Some(words));
                }
                if self.sessions.turn_in_flight(&target) || store.takes_on(&target, |task| self.sessions.turn_in_flight(task)) {
                    return Ok(None);
                }
                ask(Asking::Start, &target, title, Some(words))
            }
        }
    }

    pub(super) async fn answer_nemo(&self, params: Value) -> Result<RpcReply, RpcError> {
        if matches!(zeron_rpc::caller(), Caller::Agent { .. }) {
            return Err(failed("Only the person answers what Nemo asks"));
        }
        let p: AnswerParams = parse_params(params)?;
        let Some(asked) = self.nemo_settings()?.answered(&p.id).map_err(failed)? else {
            return Err(failed("This was already answered, or Nemo has asked for something else since."));
        };
        let Approval { what, target, title, .. } = &asked.approval;
        let act = format!("{} \"{}\"", asking(*what), wakes::quoted_result(title));
        if !p.allow {
            if let Some(nemo) = self.current_nemo()? {
                self.sessions.delegations().never_sent(&nemo.id, target);
            }
            if *what == Asking::Start && self.never_ran(target) {
                self.archive_settled(target);
            }
            self.tell_nemo(format!(
                "The person refused: you may not {act}. This is Helm, not the person. Leave it there; say so in one short sentence."
            ))?;
            return RpcReply::value(&json!({ "done": false }));
        }
        match Box::pin(self.handle(&asked.method, asked.params.clone())).await {
            Ok(reply) => {
                let result = match reply {
                    RpcReply::Value(value) => value,
                    RpcReply::Stream(_) => Value::Null,
                };
                // What was started or written to is told once the task ends.
                if !matches!(what, Asking::Start | Asking::Message) {
                    self.tell_nemo(format!(
                        "The person agreed to {act}. This is Helm, not the person. What came of it:\n{}\nTell them in one sentence.",
                        wakes::quoted_result(&result.to_string())
                    ))?;
                }
                RpcReply::value(&json!({ "done": true, "result": result }))
            }
            Err(error) => {
                self.tell_nemo(format!(
                    "The person agreed to {act}, but it failed. This is Helm, not the person. The error:\n{}\nTell them in one sentence.",
                    wakes::quoted_result(&error.to_string())
                ))?;
                Err(error)
            }
        }
    }

    fn never_ran(&self, task: &str) -> bool {
        self.doc_host
            .open(task)
            .ok()
            .and_then(|handle| handle.doc().read_entries_shared().ok())
            .is_some_and(|entries| entries.is_empty())
    }

    /// Tells Nemo something at its next free moment.
    fn tell_nemo(&self, body: String) -> Result<(), RpcError> {
        let Some(nemo) = self.current_nemo()? else {
            return Ok(());
        };
        let notice = WakeNotice { kind: WakeKind::Results, tasks: Vec::new(), open: 0 };
        let text = wakes::wake_message(&notice, &body);
        let doc_host = self.doc_host.clone();
        self.doc_host.spawn_worker(async move {
            let id = format!("answered-{}", uuid::Uuid::new_v4());
            for _ in 0..TELL_TRIES {
                match doc_host.deliver_wake(&nemo.id, &id, &text).await {
                    Ok(true) => return,
                    Ok(false) => tokio::time::sleep(TELL_EVERY).await,
                    Err(error) => {
                        tracing::warn!(%error, "Nemo wasn't told what the person answered");
                        return;
                    }
                }
            }
        });
        Ok(())
    }
}
