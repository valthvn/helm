//! Nemo's tools: what the orchestrator can do, and all it can do. None of them edits code.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use zeron_proto::{AgentAccountsSnapshot, Chat, HarnessId, ReasoningLevel, SessionStatus};
use zeron_rpc::methods;

use super::{
    ActArgs, AnswerArg, ChatKind, CreateChatArgs, ReadChatArgs, RespondArgs, SendArgs, ToolDef, Tools, parse,
};
use super::nemo_bots;
use crate::zeron::{resolve_chat_in, session_for, short};

const STOP_LIMIT: Duration = Duration::from_secs(15);

const LIST_PROJECTS: &str = "list_projects";
const LIST_TASKS: &str = "list_tasks";
const READ_TASK: &str = "read_task";
const LIST_AGENTS: &str = "list_agents";
const START_TASK: &str = "start_task";
const MESSAGE_TASK: &str = "message_task";
const SET_TASK_MODEL: &str = "set_task_model";
const ANSWER_TASK: &str = "answer_task";
const STOP_TASK: &str = "stop_task";
const CONTINUE_TASK: &str = "continue_task";
const KEEP_TASK: &str = "keep_task";
const DISCARD_TASK: &str = "discard_task";
const PUSH_PROJECT: &str = "push_project";
const SHOW: &str = "show";
const READ_MEMORY: &str = "read_memory";
const REMEMBER: &str = "remember";
const FORGET: &str = "forget";

const ASKED: &str = "Helm asks the person: this isn't done yet. Tell them in one sentence what waits for them, then end your turn: you're told what they decided.";
const SMALL_TASK_TITLES: [&str; 3] = ["Petites tâches", "Small jobs", "小任务"];
const SMALL_JOB_REUSE_NOTE: &str = "New small job, separate from the ones before. First bring your copy up to date with the project's current branch, without losing work not kept yet.";

pub(super) fn catalog() -> Vec<ToolDef> {
    let task = json!({ "type": "string", "description": "The task's id, or its exact title." });
    let about = json!({ "type": "string", "description": "The project it is about (id or name). Omit it for what holds everywhere: the person's preferences." });
    let mut tools = vec![
        ToolDef {
            name: LIST_PROJECTS,
            description: "The person's projects: id, name and folder.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        ToolDef {
            name: LIST_TASKS,
            description: "The tasks in every project, newest first: title, project, agent and state. Tasks the person started are listed too.",
            input_schema: json!({ "type": "object", "properties": {
                "project": { "type": "string", "description": "Only this project's (id or name)." },
                "limit": { "type": "integer", "default": 30 }
            } }),
        },
        ToolDef {
            name: READ_TASK,
            description: "A task's latest messages, and the question it is waiting on, if any.",
            input_schema: json!({ "type": "object", "properties": {
                "task": task,
                "limit": { "type": "integer", "default": 6 }
            }, "required": ["task"] }),
        },
        ToolDef {
            name: LIST_AGENTS,
            description: "The agents that can carry out a task, whether each is ready, and how much of each subscription is left. leftPercent is null when Helm doesn't know: that isn't full.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        ToolDef {
            name: START_TASK,
            description: "Give one piece of work to an agent, in one project. It works in its own copy of the project, in the background: this returns at once and you're told when it ends. For several, call it once each. When the person changes their mind about a task, name it in `replaces`: it is stopped before the new one starts.",
            input_schema: json!({ "type": "object", "properties": {
                "project": { "type": "string", "description": "The project's id or name (list_projects)." },
                "title": { "type": "string", "description": "A few words the person will recognise." },
                "prompt": { "type": "string", "description": "The whole request for the agent, which hasn't seen this conversation: the goal, what matters to the person, and how to tell it is done." },
                "agent": { "type": "string", "description": "An agent's id (list_agents). Omit it unless the person asked for one, or its quota matters." },
                "model": { "type": "string", "description": "Only when the person asked for one." },
                "access": { "type": "string", "enum": ["read-only", "supervised", "auto-accept-edits", "auto", "full-access"], "description": "What the agent may do without asking the person. Omit it for the project's own level (list_projects), which is also the widest you can give. read-only: it reads and searches the project, the rest is refused. supervised: it asks before every change and command. auto-accept-edits: it edits the project and asks for the rest. Only when the person wants to be asked; not every agent can." },
                "replaces": { "type": "string", "description": "A task this one takes the place of." },
                "small": { "type": "string", "enum": SMALL_TASK_TITLES, "description": "For a job of a few minutes with nothing to choose, such as adding a line to a document: it goes to the project's shared task of that name instead of a new one." }
            }, "required": ["project", "title", "prompt"] }),
        },
        ToolDef {
            name: MESSAGE_TASK,
            description: "Say something more to a task's agent: a correction, or the next step once it has finished. You're told when it ends.",
            input_schema: json!({ "type": "object", "properties": {
                "task": task,
                "text": { "type": "string" }
            }, "required": ["task", "text"] }),
        },
        ToolDef {
            name: SET_TASK_MODEL,
            description: "Change a task's model or reasoning effort on its current agent, keeping its conversation.",
            input_schema: json!({ "type": "object", "properties": {
                "task": task,
                "model": { "type": "string", "description": "A model id offered by the task's current agent." },
                "effort": { "type": "string", "description": "Only when the person asked for one." }
            }, "required": ["task", "model"] }),
        },
        ToolDef {
            name: ANSWER_TASK,
            description: "Answer the question a task is waiting on (read_task shows it), with what the person said or what you already know from them. When it asks leave to act (options Yes and No), only pass on the yes or no the person just gave you for that task: Helm checks it was said.",
            input_schema: json!({ "type": "object", "properties": {
                "task": task,
                "answers": { "type": "array", "items": { "type": "object", "properties": {
                    "question_id": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" }, "description": "The options chosen, or free text." }
                }, "required": ["question_id", "labels"] } }
            }, "required": ["task", "answers"] }),
        },
        ToolDef {
            name: STOP_TASK,
            description: "Stop a task's agent. Its work so far stays where it is.",
            input_schema: json!({ "type": "object", "properties": { "task": task }, "required": ["task"] }),
        },
        ToolDef {
            name: CONTINUE_TASK,
            description: "Go on with a task that is paused because its subscription ran out, the way the person chose: now, with another agent that takes over its work and conversation, or once the quota is back. Only after they chose.",
            input_schema: json!({ "type": "object", "properties": {
                "task": task,
                "when": { "type": "string", "enum": ["now", "later", "never"], "description": "later waits for the quota to come back, then goes on by itself; never gives up such a wait." },
                "agent": { "type": "string", "description": "With now: the agent that takes over (list_agents). Omit it to try the same one again." },
                "model": { "type": "string", "description": "Only when the person asked for one." },
                "at": { "type": "string", "description": "With later: when to go on (RFC 3339), only when the person said or Helm doesn't know when the quota comes back." }
            }, "required": ["task", "when"] }),
        },
        ToolDef {
            name: KEEP_TASK,
            description: "Bring a finished task's work into its project, on the branch the person is on. Helm asks the person first.",
            input_schema: json!({ "type": "object", "properties": { "task": task }, "required": ["task"] }),
        },
        ToolDef {
            name: DISCARD_TASK,
            description: "Throw a finished task's work away for good. Helm asks the person first.",
            input_schema: json!({ "type": "object", "properties": { "task": task }, "required": ["task"] }),
        },
        ToolDef {
            name: PUSH_PROJECT,
            description: "Send a project's current branch to its remote (GitHub, for one). Helm asks the person first.",
            input_schema: json!({ "type": "object", "properties": {
                "project": { "type": "string", "description": "The project's id or name (list_projects)." }
            }, "required": ["project"] }),
        },
        ToolDef {
            name: SHOW,
            description: "Open something in the person's right panel. `preview`: the running preview of a task. `file`: one of a task's files. `changes`: what a task changed. `page`: a page you write, for something worth seeing rather than hearing.",
            input_schema: json!({ "type": "object", "properties": {
                "what": { "type": "string", "enum": ["preview", "file", "changes", "page"] },
                "task": task,
                "path": { "type": "string", "description": "For a file: its path in the task's folder." },
                "line": { "type": "integer", "minimum": 1, "description": "For a file: the line to go to." },
                "title": { "type": "string", "description": "For a page: a short name for its tab." },
                "html": { "type": "string", "description": "For a page: a whole HTML document, readable in a narrow panel, with its styles and scripts inside. It has no network, so no address loads: draw with SVG or canvas, embed images as data URLs. It can't act on Helm or on files, nor send you anything." }
            }, "required": ["what"] }),
        },
        ToolDef {
            name: READ_MEMORY,
            description: "All you remember, as it is now. You were given it when this conversation began: read it again only when the person says they changed it, or before you forget a line.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        ToolDef {
            name: REMEMBER,
            description: "Note one short sentence for later conversations. Passwords and keys are refused.",
            input_schema: json!({ "type": "object", "properties": {
                "text": { "type": "string" },
                "project": about,
                "person_asked": { "type": "boolean", "default": false, "description": "True when the person told you to remember this." }
            }, "required": ["text"] }),
        },
        ToolDef {
            name: FORGET,
            description: "Take one line out of what you remember, given word for word.",
            input_schema: json!({ "type": "object", "properties": {
                "text": { "type": "string" },
                "project": about,
                "person_asked": { "type": "boolean", "default": false, "description": "True when the person told you to forget this." }
            }, "required": ["text"] }),
        },
    ];
    tools.extend(nemo_bots::catalog());
    tools
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListTasksArgs {
    project: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadTaskArgs {
    task: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartTaskArgs {
    project: String,
    title: String,
    prompt: String,
    agent: Option<String>,
    model: Option<String>,
    access: Option<String>,
    replaces: Option<String>,
    small: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageTaskArgs {
    task: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetTaskModelArgs {
    task: String,
    model: String,
    effort: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerTaskArgs {
    task: String,
    answers: Vec<AnswerArg>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContinueArgs {
    task: String,
    when: String,
    agent: Option<String>,
    model: Option<String>,
    at: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneTaskArgs {
    task: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowArgs {
    what: String,
    task: Option<String>,
    path: Option<String>,
    line: Option<u32>,
    title: Option<String>,
    html: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryArgs {
    text: String,
    project: Option<String>,
    #[serde(default)]
    person_asked: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PushArgs {
    project: String,
}

/// Whether what the engine answered to a command is that the person is asked first.
fn asked(id: &Value) -> bool {
    id.as_str().is_some_and(|id| id.starts_with(zeron_proto::nemo::ASKED_PREFIX))
}

impl Tools {
    pub(crate) fn is_nemo(&self) -> bool {
        self.zeron
            .origin()
            .chat_id
            .as_deref()
            .is_some_and(zeron_proto::nemo::is_nemo_chat)
    }

    pub(super) async fn nemo_call(&self, name: &str, args: Value) -> Result<Value, String> {
        let args = if args.is_null() { json!({}) } else { args };
        let result = match name {
            LIST_PROJECTS => self.nemo_projects().await,
            LIST_TASKS => self.nemo_tasks(parse(args)?).await,
            READ_TASK => self.nemo_read(parse(args)?).await,
            LIST_AGENTS => self.nemo_agents().await,
            START_TASK => Box::pin(self.nemo_start(parse(args)?)).await,
            MESSAGE_TASK => Box::pin(self.nemo_message(parse(args)?)).await,
            SET_TASK_MODEL => self.nemo_set_model(parse(args)?).await,
            ANSWER_TASK => self.nemo_answer(parse(args)?).await,
            STOP_TASK => self.nemo_stop(parse(args)?).await,
            CONTINUE_TASK => self.nemo_continue(parse(args)?).await,
            KEEP_TASK => self.nemo_settle(methods::KEEP_TASK, parse(args)?).await,
            DISCARD_TASK => self.nemo_settle(methods::DISCARD_TASK, parse(args)?).await,
            PUSH_PROJECT => self.nemo_push(parse(args)?).await,
            SHOW => self.nemo_show(parse(args)?).await,
            READ_MEMORY => self.nemo_memory().await,
            REMEMBER => self.nemo_note(methods::REMEMBER, parse(args)?).await,
            FORGET => self.nemo_note(methods::FORGET, parse(args)?).await,
            other if nemo_bots::handles(other) => nemo_bots::call(self, other, args).await,
            other => return Err(format!("unknown tool: {other}")),
        };
        result.map_err(|e| format!("{e:#}"))
    }

    /// A task by id, id prefix or title: never Nemo's own conversation, nor an agent's subagent.
    async fn task(&self, key: &str) -> anyhow::Result<Chat> {
        let mut chats = self.zeron.chats().await?;
        chats.retain(|c| c.is_top_level() && !c.archived);
        resolve_chat_in(&chats, key.trim()).map_err(|_| {
            anyhow::anyhow!("no single task matches {key:?} (see list_tasks)")
        })
    }

    async fn nemo_projects(&self) -> anyhow::Result<Value> {
        let listed = self.list_projects().await?;
        Ok(json!({
            "projects": listed["projects"].as_array().into_iter().flatten().map(|p| json!({
                "id": p["id"], "name": p["name"], "path": p["path"], "access": p["access"],
            })).collect::<Vec<_>>()
        }))
    }

    async fn nemo_tasks(&self, args: ListTasksArgs) -> anyhow::Result<Value> {
        let (mut chats, spaces, sessions) =
            tokio::try_join!(self.zeron.chats(), self.zeron.spaces(), self.zeron.sessions())?;
        chats.retain(|c| c.is_top_level() && !c.archived);
        if let Some(project) = args.project.as_deref() {
            let space = self.zeron.resolve_space(project).await?;
            chats.retain(|c| c.space_id.as_deref() == Some(space.id.as_str()));
        }
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_message_at.unwrap_or(c.created_at)));
        let total = chats.len();
        let now = chrono::Utc::now();
        Ok(json!({
            "total": total,
            "tasks": chats.iter().take(args.limit.unwrap_or(30).clamp(1, 200)).map(|c| {
                let session = session_for(&sessions, c);
                json!({
                    "id": c.id,
                    "title": c.title,
                    "project": c.space_id.as_deref()
                        .and_then(|id| spaces.iter().find(|s| s.id == id))
                        .map(|s| s.display_name()),
                    "agent": c.config.as_ref().map(|config| config.harness),
                    "state": zeron_proto::view::display_status(c, session.as_ref(), now),
                    "pausedForQuota": session.as_ref().is_some_and(zeron_proto::Session::paused_for_quota),
                    "lastTurn": session.as_ref().and_then(|s| s.last_turn_outcome).map(|o| o.status),
                    "lastMessageAt": c.last_message_at,
                })
            }).collect::<Vec<_>>()
        }))
    }

    async fn nemo_read(&self, args: ReadTaskArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        self.read_chat(ReadChatArgs {
            chat: task.id,
            limit: Some(args.limit.unwrap_or(6).clamp(1, 40)),
            offset: 0,
            include_reasoning: false,
            include_tools: Some(false),
        })
        .await
    }

    async fn nemo_agents(&self) -> anyhow::Result<Value> {
        let harnesses = self.zeron.harnesses().await?;
        let accounts: AgentAccountsSnapshot = match self.zeron.call(methods::LIST_AGENT_ACCOUNTS, json!({})).await {
            Ok(value) => serde_json::from_value(value).unwrap_or_default(),
            Err(_) => AgentAccountsSnapshot::default(),
        };
        Ok(json!({
            "agents": harnesses.iter().filter(|h| h.available()).map(|h| json!({
                "id": h.id,
                "name": h.name,
                "ready": h.connected(),
                "subscriptions": accounts.accounts.iter().filter(|a| a.harness == h.id).map(|a| json!({
                    "plan": a.plan_label,
                    "inUse": a.active,
                    "leftPercent": left_percent(a),
                    "windows": a.usage_windows.iter().map(|w| json!({
                        "name": w.label,
                        "leftPercent": percent(1.0 - w.used_fraction),
                        "resetsAt": w.resets_at,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>()
        }))
    }

    async fn nemo_start(&self, args: StartTaskArgs) -> anyhow::Result<Value> {
        anyhow::ensure!(!args.prompt.trim().is_empty(), "prompt is empty");
        if let Some(small) = args.small.as_deref() {
            anyhow::ensure!(
                args.replaces.is_none(),
                "start_task can't use `small` with `replaces`: small jobs reuse their project's shared task; use `replaces` only for a normal new task"
            );
            anyhow::ensure!(
                SMALL_TASK_TITLES.contains(&small),
                "small must be one of: {}",
                SMALL_TASK_TITLES.join(", ")
            );
            let space = self.zeron.resolve_space(&args.project).await?;
            let (chats, sessions) = tokio::try_join!(self.zeron.chats(), self.zeron.sessions())?;
            let shared = chats
                .into_iter()
                .filter(|chat| {
                    chat.is_top_level()
                        && !chat.archived
                        && chat.space_id.as_deref() == Some(space.id.as_str())
                        && chat
                            .title
                            .as_deref()
                            .is_some_and(|title| SMALL_TASK_TITLES.contains(&title))
                })
                .filter(|chat| {
                    args.agent.as_deref().is_none_or(|agent| {
                        chat.config
                            .as_ref()
                            .is_some_and(|config| config.harness.as_str() == agent.trim())
                    })
                })
                .filter(|chat| {
                    args.model.as_deref().is_none_or(|model| {
                        chat.config
                            .as_ref()
                            .and_then(|config| config.model.as_deref())
                            == Some(model)
                    })
                })
                .filter(|chat| {
                    args.access.as_deref().is_none_or(|access| {
                        chat.config.as_ref().is_some_and(|config| json!(config.access) == access)
                    })
                })
                .filter(|chat| {
                    let has = chat.config.as_ref().map(|config| config.access).unwrap_or_default();
                    space.access.is_none_or(|level| has.capped_at(level) == has)
                })
                .filter(|chat| {
                    !session_for(&sessions, chat)
                        .is_some_and(|session| session.paused_for_quota())
                })
                .max_by_key(|chat| chat.last_message_at.unwrap_or(chat.created_at));
            if let Some(task) = shared {
                let text = format!(
                    "{}\n{}\n\n{}",
                    args.title.trim(),
                    SMALL_JOB_REUSE_NOTE,
                    args.prompt.trim()
                );
                let sent = self
                    .send_message(
                        SendArgs {
                            chat: task.id.clone(),
                            text,
                            mode: Some("queue".into()),
                            wait: false,
                            wake: Default::default(),
                            peer: true,
                            timeout_secs: None,
                        },
                        0,
                    )
                    .await?;
                let waits = asked(&sent["sent"]["id"]);
                return Ok(json!({
                    "task": task.id,
                    "title": task.title,
                    "project": space.display_name(),
                    "agent": task.config.as_ref().map(|config| config.harness),
                    "access": task.config.as_ref().map(|config| config.access),
                    "state": if waits { "waits for the person" } else { "working" },
                    "stopped": null,
                    "warning": null,
                    "note": if waits { ASKED } else { "Under way. Tell the person in one sentence, then end your turn: you're told when it ends." },
                    "reused": true,
                }));
            }
        }
        let replaces = match args.replaces.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(key) => Some(self.task(key).await?),
            None => None,
        };
        let replaced = replaces.as_ref().map(|c| c.id.clone());
        let title = args.small.unwrap_or(args.title);
        let created = self
            .create_chat(
                CreateChatArgs {
                    kind: Some(ChatKind::Chat),
                    project: Some(args.project),
                    harness: args.agent,
                    model: args.model,
                    title: Some(title),
                    prompt: Some(args.prompt),
                    access: args.access,
                    replaces,
                    ..Default::default()
                },
                0,
            )
            .await?;
        let waits = asked(&created["sent"]["id"]);
        Ok(json!({
            "task": created["chatId"],
            "title": created["title"],
            "project": created["project"]["name"],
            "agent": created["harness"],
            "access": created["access"],
            "state": if waits { "waits for the person" } else { "working" },
            "accessCapped": created["accessCapped"],
            "stopped": replaced,
            "warning": created["warning"],
            "note": if waits { ASKED } else { "Under way. Tell the person in one sentence, then end your turn: you're told when it ends." },
            "reused": false,
        }))
    }

    async fn nemo_message(&self, args: MessageTaskArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        let sent = self
            .send_message(
                SendArgs {
                    chat: task.id.clone(),
                    text: args.text,
                    mode: None,
                    wait: false,
                    wake: Default::default(),
                    peer: true,
                    timeout_secs: None,
                },
                0,
            )
            .await?;
        if asked(&sent["sent"]["id"]) {
            return Ok(json!({ "task": task.id, "title": task.title, "delivery": "waits for the person", "note": ASKED }));
        }
        Ok(json!({ "task": task.id, "title": task.title, "delivery": sent["sent"]["delivery"] }))
    }

    async fn nemo_set_model(&self, args: SetTaskModelArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        let current = task.config.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "task {:?} has no agent or model to change",
                task.title.as_deref().unwrap_or(&task.id)
            )
        })?;
        let harness = current.harness;
        let models = self.zeron.models(harness).await?;
        let asked_model = args.model.trim();
        anyhow::ensure!(!asked_model.is_empty(), "model is empty");
        let model = if let Some(model) = models.iter().find(|m| m.id == asked_model) {
            model
        } else if let Some((prefix, _)) = asked_model.split_once('/')
            && let Some(agent) = HarnessId::from_slug(prefix)
            && agent != harness
        {
            anyhow::bail!(
                "model {asked_model:?} belongs to {}, but this task runs on {}. set_task_model keeps a task on its agent: use continue_task to switch this task's agent, or start_task for a new task",
                agent.as_str(),
                harness.as_str()
            )
        } else {
            let candidate = asked_model
                .split_once('/')
                .and_then(|(prefix, rest)| (prefix == harness.as_str()).then_some(rest))
                .unwrap_or(asked_model);
            models.iter().find(|m| m.id == candidate).ok_or_else(|| {
                let available = models
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                anyhow::anyhow!(
                    "model {asked_model:?} is not offered by {}; available: {}. If it belongs to another agent, use continue_task to switch this task's agent or start_task for a new task",
                    harness.as_str(),
                    if available.is_empty() { "none" } else { &available }
                )
            })?
        };
        let requested_effort = args
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|effort| !effort.is_empty());
        let effort = match requested_effort {
            Some(word) => Some(
                model
                    .reasoning_levels
                    .iter()
                    .copied()
                    .find(|level| reasoning_word(*level).as_str() == word)
                    .ok_or_else(|| {
                        let available = model
                            .reasoning_levels
                            .iter()
                            .map(|level| reasoning_word(*level))
                            .collect::<Vec<_>>()
                            .join(", ");
                        anyhow::anyhow!(
                            "model {:?} has no effort {word:?}; available: {}",
                            model.id,
                            if available.is_empty() { "none" } else { &available }
                        )
                    })?,
            ),
            None => None,
        };

        let mut config = current.clone();
        let model_changed = current.model.as_deref() != Some(model.id.as_str());
        config.model = Some(model.id.clone());
        if let Some(level) = effort {
            config.reasoning = Some(level);
            config.unrecognized_reasoning = None;
        } else if model_changed {
            if config
                .reasoning
                .is_some_and(|level| !model.reasoning_levels.contains(&level))
            {
                config.reasoning = None;
            }
            config.unrecognized_reasoning = None;
        }
        let model_id = config.model.clone();
        let changed_effort = config.reasoning;
        if config == current {
            let note = if config.reasoning.is_some() {
                "That task already uses that model and effort."
            } else {
                "That task already uses that model."
            };
            return Ok(json!({
                "task": task.id,
                "title": task.title,
                "model": model_id,
                "effort": changed_effort,
                "changed": false,
                "note": note,
            }));
        }

        let sessions = self.zeron.sessions().await?;
        let working = session_for(&sessions, &task).is_some_and(|s| s.status == SessionStatus::Working);
        let said = self
            .zeron
            .mutate(json!({
                "op": "setChatConfig",
                "chatId": task.id,
                "config": config,
            }))
            .await?;
        if asked(&said["commandId"]) {
            return Ok(json!({
                "task": task.id,
                "title": task.title,
                "model": model_id,
                "effort": changed_effort,
                "changed": false,
                "note": ASKED,
            }));
        }
        Ok(json!({
            "task": task.id,
            "title": task.title,
            "model": model_id,
            "effort": changed_effort,
            "changed": true,
            "note": if working {
                "The task is working: the change applies to its next message."
            } else {
                "The task's next message will use it."
            },
        }))
    }

    async fn nemo_answer(&self, args: AnswerTaskArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        let sent = self
            .respond_to_input(RespondArgs {
                chat: task.id.clone(),
                request_id: None,
                answers: args.answers,
                peer: true,
            })
            .await?;
        if asked(&sent["commandId"]) {
            return Ok(json!({ "task": task.id, "title": task.title, "answered": false, "note": ASKED }));
        }
        Ok(json!({ "task": task.id, "title": task.title, "answered": true }))
    }

    async fn nemo_stop(&self, args: OneTaskArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        self.stop_and_wait(&task).await?;
        Ok(json!({ "task": task.id, "title": task.title, "stopped": true }))
    }

    async fn nemo_continue(&self, args: ContinueArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        let said = self
            .zeron
            .call(
                methods::CONTINUE_TASK,
                json!({ "chatId": task.id, "when": args.when, "harness": args.agent, "model": args.model, "at": args.at }),
            )
            .await?;
        if asked(&said["commandId"]) {
            return Ok(json!({ "task": task.id, "title": task.title, "done": false, "note": ASKED }));
        }
        Ok(json!({
            "task": task.id,
            "title": task.title,
            "state": match args.when.as_str() {
                "now" => "working",
                "later" => "waits for its quota",
                _ => "paused",
            },
            "goesOnAt": said["waitsUntil"],
        }))
    }

    async fn nemo_settle(&self, method: &str, args: OneTaskArgs) -> anyhow::Result<Value> {
        let task = self.task(&args.task).await?;
        self.zeron.call(method, json!({ "chatId": task.id })).await?;
        Ok(json!({ "task": task.id, "title": task.title, "done": false, "note": ASKED }))
    }

    async fn nemo_show(&self, args: ShowArgs) -> anyhow::Result<Value> {
        let task = match args.task.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(key) => Some(self.task(key).await?),
            None => None,
        };
        let params = json!({
            "what": args.what,
            "chatId": task.as_ref().map(|t| &t.id),
            "path": args.path,
            "line": args.line,
            "title": args.title,
            "html": args.html,
        });
        self.zeron.call(methods::SHOW_PERSON, params).await?;
        Ok(json!({ "shown": args.what, "task": task.map(|t| t.title) }))
    }

    async fn nemo_memory(&self) -> anyhow::Result<Value> {
        let files = self.zeron.call(methods::NEMO_MEMORY, json!({})).await?;
        Ok(json!({
            "memory": files.as_array().into_iter().flatten().map(|f| json!({
                "about": f["name"], "project": f["project"], "text": f["text"],
            })).collect::<Vec<_>>()
        }))
    }

    async fn nemo_note(&self, method: &str, args: MemoryArgs) -> anyhow::Result<Value> {
        let project = match args.project.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            Some(key) => Some(self.zeron.resolve_space(key).await?),
            None => None,
        };
        let params = json!({
            "projectId": project.as_ref().map(|p| &p.id),
            "text": args.text,
            "personAsked": args.person_asked,
        });
        let done = self.zeron.call(method, params).await?;
        Ok(json!({ "about": project.map_or("the person's preferences".into(), |p| p.display_name().to_owned()), "changed": done["changed"] }))
    }

    async fn nemo_push(&self, args: PushArgs) -> anyhow::Result<Value> {
        let project = self.zeron.resolve_space(&args.project).await?;
        self.zeron.call(methods::PUSH_PROJECT, json!({ "projectId": project.id })).await?;
        Ok(json!({ "project": project.display_name(), "done": false, "note": ASKED }))
    }

    /// Stops a task and returns once its agent has let go, so that what takes its place never runs beside it.
    pub(super) async fn stop_and_wait(&self, task: &Chat) -> anyhow::Result<()> {
        let sent = self.interrupt_chat(ActArgs { chat: task.id.clone(), peer: true }).await?;
        anyhow::ensure!(
            !asked(&sent["commandId"]),
            "the person started that task, so Helm asks them whether to stop it: tell them so and end your turn. You're \
             told what they decided; only then start anything in its place"
        );
        let deadline = tokio::time::Instant::now() + STOP_LIMIT;
        loop {
            let sessions = self.zeron.sessions().await?;
            let busy = session_for(&sessions, task)
                .is_some_and(|s| matches!(s.status, SessionStatus::Working | SessionStatus::AwaitingInput));
            if !busy {
                return Ok(());
            }
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "task {} didn't stop in time, so nothing else was started",
                short(&task.id)
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

fn percent(fraction: f32) -> i64 {
    (f64::from(fraction).clamp(0.0, 1.0) * 100.0).round() as i64
}

/// What is left of a subscription: its tightest window. None when no window is known.
fn left_percent(account: &zeron_proto::AgentAccount) -> Option<i64> {
    account.left_fraction().map(percent)
}

fn reasoning_word(level: ReasoningLevel) -> String {
    serde_json::to_value(level)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}
