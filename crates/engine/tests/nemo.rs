//! Nemo from the person's message to its tasks: a scripted brain uses its real tools inside its own turns.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

use zeron_doc::{MessagePart, MessageRole, MessageStatus, SessionCommandPayload};
use zeron_engine::delegation::Timing;
use zeron_engine::{EngineCore, HarnessRegistry};
use zeron_harness::{Harness, HarnessError, RunControls};
use zeron_mcp::{Origin, Tools, Zeron};
use zeron_proto::bots::Outcome;
use zeron_proto::delegation::wake_notice;
use zeron_proto::nemo::{Approval, Asking};
use zeron_proto::{
    AgentEvent, DoneStatus, HarnessId, Model, ReasoningLevel, RunRequest, SandboxLevel, SessionStatus, SteeringMode,
    UserInputQuestion, WakeKind,
};
use zeron_rpc::{RpcService, methods};

const BRAIN: HarnessId = HarnessId::ClaudeCode;
const WORKER: HarnessId = HarnessId::Codex;

#[derive(Default)]
struct Stage {
    engine: OnceLock<Arc<dyn RpcService>>,
    gates: Mutex<HashMap<String, watch::Sender<bool>>>,
    nemo: Mutex<Vec<RunRequest>>,
    worked: Mutex<Vec<(String, PathBuf)>>,
    /// What each agent was sent, in full.
    prompts: Mutex<Vec<(HarnessId, String)>>,
    /// The agents whose subscription ran out.
    dry: Mutex<Vec<HarnessId>>,
}

impl Stage {
    fn gate(&self, name: &str) -> watch::Receiver<bool> {
        self.gates
            .lock()
            .unwrap()
            .entry(name.to_owned())
            .or_insert_with(|| watch::channel(false).0)
            .subscribe()
    }

    fn open(&self, name: &str) {
        drop(self.gate(name));
        self.gates.lock().unwrap()[name].send_replace(true);
    }

    async fn tool(&self, chat: &str, name: &str, args: Value) -> Result<Value, String> {
        let engine = zeron_rpc::agent_service(self.engine.get().unwrap().clone(), chat.to_owned());
        let origin = Origin { chat_id: Some(chat.to_owned()), ..Default::default() };
        Tools::new(Arc::new(Zeron::with_client(zeron_rpc::memory_client(engine), origin)))
            .call(name, args)
            .await
    }
}

/// As Nemo's brain, "use <tool> <json>" calls that tool and says what came back. As a task's agent, "hold <name>"
/// works until it is let go or stopped, and "ask" asks a question.
struct Scripted {
    id: HarnessId,
    stage: Arc<Stage>,
}

async fn play(id: HarnessId, stage: &Stage, request: &RunRequest, controls: &mut RunControls) -> Result<String, DoneStatus> {
    let prompt = request.prompt.as_str();
    if request.orchestrates() {
        stage.nemo.lock().unwrap().push(request.clone());
        let chat = request.env[zeron_proto::ORIGIN_ENV].trim_start_matches("chat:").to_owned();
        let Some((tool, args)) = prompt.strip_prefix("use ").and_then(|p| p.split_once(' ')) else {
            return Ok("aye".into());
        };
        return Ok(match stage.tool(&chat, tool, serde_json::from_str(args).unwrap()).await {
            Ok(value) => value.to_string(),
            Err(error) => format!("refused: {error}"),
        });
    }
    let body = prompt.rsplit("]\n\n").next().unwrap().to_owned();
    stage.prompts.lock().unwrap().push((id, prompt.to_owned()));
    stage.worked.lock().unwrap().push((body.clone(), PathBuf::from(&request.cwd)));
    if stage.dry.lock().unwrap().contains(&id) {
        return Err(DoneStatus::Errored);
    }
    if body.contains("NOTHING_NEW_FOR_TEST") {
        return Ok("Checked everything.\n(nothing new)".into());
    }
    if let Some(name) = body.strip_prefix("hold ") {
        let mut gate = stage.gate(name);
        tokio::select! {
            () = async { drop(gate.wait_for(|open| *open).await) } => {}
            _ = controls.interrupt.cancelled() => return Err(DoneStatus::Interrupted),
        }
    }
    if body == "ask" {
        let question = UserInputQuestion {
            id: "colour".into(),
            header: "Colour".into(),
            question: "Which colour?".into(),
            options: vec!["Red".into(), "Blue".into()],
            multi_select: false,
            prefill: None,
            multiline: false,
            note: None,
        };
        let answers = (controls.request_input)(vec![question]).await.unwrap_or_default();
        return Ok(format!("painted {}", answers[0].labels[0]));
    }
    Ok(format!("did {body}"))
}

#[async_trait]
impl Harness for Scripted {
    fn id(&self) -> HarnessId {
        self.id
    }
    fn display_name(&self) -> &str {
        "Scripted"
    }
    fn supports_steering(&self) -> bool {
        false
    }
    fn steering_mode(&self) -> SteeringMode {
        SteeringMode::TurnBoundary
    }
    fn reasoning_levels(&self) -> &[ReasoningLevel] {
        &[]
    }
    fn access_modes(&self) -> &[zeron_proto::AccessMode] {
        &[zeron_proto::AccessMode::Supervised, zeron_proto::AccessMode::FullAccess]
    }

    async fn models(&self) -> Result<Vec<Model>, HarnessError> {
        let model = |id: &str, label: &str, reasoning_levels: Vec<ReasoningLevel>| Model {
            default: false,
            id: id.into(),
            label: label.into(),
            description: None,
            provider: None,
            reasoning_levels,
            options: vec![],
        };
        Ok(match self.id {
            BRAIN => vec![
                model("sonnet", "Sonnet", vec![ReasoningLevel::Medium, ReasoningLevel::High]),
                model("opus", "Opus", vec![ReasoningLevel::High]),
            ],
            WORKER => vec![
                model(
                    "gpt-5",
                    "GPT-5",
                    vec![ReasoningLevel::Low, ReasoningLevel::Medium, ReasoningLevel::High],
                ),
                model("gpt-6", "GPT-6", vec![ReasoningLevel::High]),
            ],
            _ => vec![],
        })
    }
    async fn run(
        &self,
        request: RunRequest,
        mut controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        let (tx, rx) = mpsc::channel(16);
        let (id, stage) = (self.id, self.stage.clone());
        tokio::spawn(async move {
            let status = match play(id, &stage, &request, &mut controls).await {
                Ok(text) => {
                    let _ = tx.send(Ok(AgentEvent::TextDelta { text })).await;
                    DoneStatus::Completed
                }
                Err(status) => {
                    if status == DoneStatus::Errored {
                        let message = "Codex usage limit reached — it resets in 2h.".into();
                        let _ = tx.send(Ok(AgentEvent::Error { message })).await;
                    }
                    status
                }
            };
            let _ = tx
                .send(Ok(AgentEvent::Done { status, result: None, error: None, session_id: Some("s".into()) }))
                .await;
        });
        Ok(futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) }).boxed())
    }
}

fn git(cwd: &Path, args: &[&str]) {
    let out = Command::new("git").args(args).current_dir(cwd).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn assemble(root: &Path, stage: &Arc<Stage>) -> EngineCore {
    let registry = HarnessRegistry::new();
    for id in [BRAIN, WORKER] {
        registry.register(Arc::new(Scripted { id, stage: stage.clone() }));
    }
    let core = EngineCore::assemble(&root.join("data"), Arc::new(registry), WORKER).unwrap();
    core.sessions.delegations().set_timing(Timing {
        coalesce: Duration::from_millis(100),
        question_grace: Duration::from_millis(50),
        tick: Duration::from_millis(100),
        reply_local: Duration::from_secs(2),
        reply_remote: Duration::from_millis(300),
    });
    core.sessions.set_no_ipc_port();
    core
}

struct Ship {
    dir: tempfile::TempDir,
    stage: Arc<Stage>,
    core: EngineCore,
    client: zeron_rpc::RpcClient,
    nemo: String,
}

impl Ship {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let stage = Arc::new(Stage::default());
        let core = assemble(&root, &stage);
        for name in ["site", "game"] {
            let project = root.join(name);
            std::fs::create_dir_all(&project).unwrap();
            git(&project, &["init", "-q", "-b", "main"]);
            git(&project, &["config", "user.email", "t@example.test"]);
            git(&project, &["config", "user.name", "Test"]);
            git(&project, &["commit", "-q", "--allow-empty", "-m", "init"]);
            core.workspace
                .create_space(name, &core.device_id, &project.to_string_lossy(), Some(name.into()), true)
                .unwrap();
        }
        Self::board(dir, stage, core).await
    }

    async fn board(dir: tempfile::TempDir, stage: Arc<Stage>, core: EngineCore) -> Self {
        let _ = stage.engine.set(core.rpc_service());
        let client = zeron_rpc::memory_client(core.rpc_service());
        let mut ship = Self { dir, stage, core, client, nemo: String::new() };
        ship.brain(BRAIN).await;
        ship.nemo = ship.open(false).await;
        ship
    }

    async fn brain(&self, harness: HarnessId) {
        self.client
            .call(methods::SET_NEMO_BRAIN, json!({ "brain": { "harness": harness } }))
            .await
            .unwrap();
    }

    async fn open(&self, fresh: bool) -> String {
        let opened = self.client.call(methods::OPEN_NEMO, json!({ "fresh": fresh })).await.unwrap();
        opened["chatId"].as_str().unwrap().to_owned()
    }

    async fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "never: {what}\nsaid: {:#?}\ntasks: {:#?}",
                self.said(&self.nemo),
                self.core.sessions.delegations().of_parent(&self.nemo),
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn texts(&self, chat: &str, role: MessageRole) -> Vec<String> {
        let entries = self.core.doc_host.open(chat).unwrap().doc().read_entries().unwrap();
        entries
            .iter()
            .filter(|e| e.role == role && (role == MessageRole::User || e.status == Some(MessageStatus::Complete)))
            .map(|e| {
                e.parts
                    .iter()
                    .filter_map(|p| match p {
                        MessagePart::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    fn said(&self, chat: &str) -> Vec<String> {
        self.texts(chat, MessageRole::Assistant)
    }

    /// The person writes to Nemo; what Nemo says back.
    async fn say(&self, text: &str) -> String {
        self.until("Nemo is free", |s| !s.core.sessions.turn_in_flight(&s.nemo)).await;
        let before = self.said(&self.nemo).len();
        let config = self.core.workspace.chat(&self.nemo).unwrap().unwrap().config.unwrap();
        let request = RunRequest {
            mcp: None,
            prompt: text.into(),
            harness: Some(config.harness),
            model: None,
            reasoning: None,
            model_options: Default::default(),
            cwd: self.dir.path().to_string_lossy().into_owned(),
            sandbox: SandboxLevel::ReadOnly,
            auto_approve: false,
            access: Default::default(),
            plan: false,
            code_mode: false,
            zeron_mcp_only: false,
            attachments: Vec::new(),
            resume: None,
            worktree: None,
            env: Default::default(),
            extra_mcp: Vec::new(),
            system_instructions: None,
            disable_native_subagents: false,
        };
        let message_id = uuid::Uuid::new_v4().to_string();
        self.core
            .doc_host
            .queue_command(&self.nemo, SessionCommandPayload::Run { request, message_id })
            .unwrap();
        self.until("Nemo answers", |s| s.said(&s.nemo).len() > before).await;
        self.said(&self.nemo)[before].clone()
    }

    async fn uses(&self, tool: &str, args: Value) -> Value {
        let said = self.say(&format!("use {tool} {args}")).await;
        serde_json::from_str(&said).unwrap_or_else(|_| panic!("{tool}: {said}"))
    }

    async fn start(&self, project: &str, title: &str, prompt: &str) -> String {
        let started = self
            .uses(
                "start_task",
                json!({ "project": project, "title": title, "prompt": prompt, "agent": "codex" }),
            )
            .await;
        started["task"].as_str().unwrap().to_owned()
    }

    fn status(&self, chat: &str) -> Option<SessionStatus> {
        self.core.sessions.session_status(chat).map(|s| s.status)
    }

    async fn working(&self, body: &str) {
        self.until(body, |s| s.stage.worked.lock().unwrap().iter().any(|(b, _)| b == body)).await;
    }

    fn asked(&self) -> Vec<Approval> {
        self.core.nemo.watch_approvals().borrow().clone()
    }

    async fn answer(&self, id: &str, allow: bool) -> Result<Value, zeron_rpc::RpcError> {
        self.client.call(methods::ANSWER_NEMO, json!({ "id": id, "allow": allow })).await
    }

    /// A task the person starts, not Nemo.
    async fn persons(&self, id: &str, title: &str, prompt: &str) {
        for params in [
            json!({ "op": "createChat", "chatId": id, "spaceId": "site", "deviceId": self.core.device_id,
                "config": { "harness": "codex", "sandbox": "workspace-write" } }),
            json!({ "op": "renameChat", "chatId": id, "title": title }),
        ] {
            self.client.call(methods::MUTATE, params).await.unwrap();
        }
        let request = json!({ "prompt": prompt, "harness": "codex", "cwd": self.dir.path().join("site"), "sandbox": "workspace-write" });
        let request: RunRequest = serde_json::from_value(request).unwrap();
        self.core
            .doc_host
            .queue_command(id, SessionCommandPayload::Run { request, message_id: uuid::Uuid::new_v4().to_string() })
            .unwrap();
        self.working(prompt).await;
    }

    /// What Helm told Nemo of its tasks.
    fn told(&self) -> Vec<(WakeKind, Vec<String>, String)> {
        self.texts(&self.nemo, MessageRole::User)
            .iter()
            .filter_map(|text| {
                wake_notice(text)
                    .map(|(n, body)| (n.kind, n.tasks.iter().map(|t| t.title.clone()).collect(), body.to_owned()))
            })
            .collect()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_conversation_starts_and_follows_tasks_in_every_project() {
    let ship = Ship::new().await;
    let projects = ship.uses("list_projects", json!({})).await;
    let names: Vec<&str> = projects["projects"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(names.contains(&"site") && names.contains(&"game"), "{projects}");
    let agents = ship.uses("list_agents", json!({})).await;
    assert!(agents["agents"].as_array().unwrap().iter().any(|a| a["id"] == "codex"), "{agents}");

    let page = ship.start("site", "Home page", "hold page").await;
    let score = ship.start("game", "Score", "hold score").await;
    ship.working("hold page").await;
    ship.working("hold score").await;
    for (body, place) in ship.stage.worked.lock().unwrap().iter() {
        assert!(place.join(".git").is_file(), "{body} works in its own copy: {place:?}");
    }
    let row = ship.core.workspace.chat(&page).unwrap().unwrap();
    assert!(row.is_top_level(), "a task Nemo starts is the person's to open like any other");
    assert_eq!(row.title.as_deref(), Some("Home page"));
    let nemo = ship.core.sessions.session_status(&ship.nemo).unwrap();
    assert!(nemo.status == SessionStatus::Idle && nemo.waiting.is_none(), "Nemo is free while they run: {nemo:?}");

    let listed = ship.uses("list_tasks", json!({})).await;
    assert_eq!(listed["total"], 2, "Nemo's own conversation isn't a task: {listed}");
    assert!(listed["tasks"].as_array().unwrap().iter().all(|t| t["agent"] == "codex"));

    ship.stage.open("page");
    ship.stage.open("score");
    ship.until("both are told", |s| !s.told().is_empty() && s.said(&s.nemo).last().is_some_and(|t| t == "aye")).await;
    let told = ship.told();
    assert_eq!(told.len(), 1, "tasks that end together are told together: {told:?}");
    assert_eq!(told[0].0, WakeKind::Results);
    assert_eq!(told[0].1.len(), 2);
    assert!(told[0].2.contains("did hold page") && told[0].2.contains("did hold score"), "{}", told[0].2);
    assert!(told[0].2.contains("one or two sentences"));

    let read = ship.uses("read_task", json!({ "task": score })).await;
    assert!(read.to_string().contains("did hold score"), "{read}");
    ship.uses("message_task", json!({ "task": page, "text": "bigger title" })).await;
    ship.working("bigger title").await;
    ship.until("the change is told", |s| s.told().len() == 2).await;
    assert!(ship.told()[1].2.contains("did bigger title"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_starts_a_task_with_less_access_when_asked_to() {
    let ship = Ship::new().await;
    let careful = ship
        .uses(
            "start_task",
            json!({ "project": "site", "title": "Careful", "prompt": "hold careful", "agent": "codex", "access": "supervised" }),
        )
        .await;
    assert_eq!(careful["access"], "supervised");
    let row = ship.core.workspace.chat(careful["task"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(row.config.unwrap().access, zeron_proto::AccessMode::Supervised);

    let refused = ship
        .say(r#"use start_task {"project":"site","title":"x","prompt":"y","agent":"codex","access":"auto"}"#)
        .await;
    assert!(refused.starts_with("refused") && refused.contains("cannot run Auto"), "{refused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_replaced_task_stops_before_the_new_one_starts() {
    let ship = Ship::new().await;
    let old = ship.start("site", "Blue page", "hold blue").await;
    ship.working("hold blue").await;
    let new = ship
        .uses(
            "start_task",
            json!({ "project": "site", "title": "Red page", "prompt": "hold red", "agent": "codex", "replaces": old }),
        )
        .await;
    assert_eq!(new["stopped"], json!(old));
    assert_eq!(ship.status(&old), Some(SessionStatus::Idle));
    ship.working("hold red").await;

    let refused = ship
        .say(r#"use start_task {"project":"nowhere","title":"x","prompt":"y","replaces":"Red page"}"#)
        .await;
    assert!(refused.starts_with("refused"), "{refused}");
    let red = new["task"].as_str().unwrap();
    assert_eq!(ship.status(red), Some(SessionStatus::Working), "nothing stops for a task that can't start");

    ship.uses("stop_task", json!({ "task": red })).await;
    assert_eq!(ship.status(red), Some(SessionStatus::Idle));
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(ship.told().is_empty(), "Nemo isn't told of what it stopped itself: {:?}", ship.told());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn small_jobs_share_one_task_in_each_project_and_normal_work_gets_its_own() {
    let ship = Ship::new().await;
    let first = ship
        .uses(
            "start_task",
            json!({
                "project": "site", "title": "Add the first line", "prompt": "hold first",
                "agent": "codex", "small": "Small jobs"
            }),
        )
        .await;
    assert_eq!(first["reused"], false, "{first}");
    let shared = first["task"].as_str().unwrap().to_owned();
    assert_eq!(
        ship.core.workspace.chat(&shared).unwrap().unwrap().title.as_deref(),
        Some("Small jobs")
    );
    ship.working("hold first").await;

    let second = ship
        .uses(
            "start_task",
            json!({
                "project": "site", "title": "Add the second line", "prompt": "hold second",
                "agent": "codex", "small": "Small jobs"
            }),
        )
        .await;
    assert_eq!(second["reused"], true, "{second}");
    assert_eq!(second["task"], json!(shared));
    assert_eq!(second["title"], "Small jobs");
    assert_eq!(second["project"], "site");
    assert_eq!(second["agent"], "codex");
    assert_eq!(
        ship.stage.prompts.lock().unwrap().len(),
        1,
        "the second small job waits for the running turn"
    );

    ship.stage.open("first");
    ship.until("the queued small job runs", |s| {
        s.stage
            .worked
            .lock()
            .unwrap()
            .iter()
            .any(|(body, _)| body.contains("hold second"))
    })
    .await;
    let prompts = ship.stage.prompts.lock().unwrap();
    let second_prompt = prompts
        .iter()
        .find(|(_, prompt)| prompt.contains("hold second"))
        .unwrap()
        .1
        .clone();
    assert!(
        second_prompt.contains("Add the second line\nNew small job, separate from the ones before."),
        "{second_prompt}"
    );
    assert!(
        second_prompt.contains(
            "First bring your copy up to date with the project's current branch, without losing work not kept yet."
        ),
        "{second_prompt}"
    );
    drop(prompts);

    let game = ship
        .uses(
            "start_task",
            json!({
                "project": "game", "title": "Tweak the score", "prompt": "hold game",
                "agent": "codex", "small": "Petites tâches"
            }),
        )
        .await;
    assert_eq!(game["reused"], false, "{game}");
    assert_ne!(game["task"], json!(shared));

    let normal = ship
        .uses(
            "start_task",
            json!({
                "project": "site", "title": "Redesign the page", "prompt": "hold normal", "agent": "codex"
            }),
        )
        .await;
    assert_eq!(normal["reused"], false, "{normal}");
    assert_ne!(normal["task"], json!(shared));

    let refused = ship
        .say(&format!(
            "use start_task {}",
            json!({
                "project": "site", "title": "Replace", "prompt": "work", "small": "Small jobs", "replaces": shared
            })
        ))
        .await;
    assert!(
        refused.starts_with("refused") && refused.contains("small") && refused.contains("replaces"),
        "{refused}"
    );

    let listed = ship.uses("list_tasks", json!({})).await;
    assert_eq!(listed["total"], 3, "{listed}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_changes_a_tasks_model_in_place_and_refuses_unknown_models() {
    let ship = Ship::new().await;
    let task = ship.start("site", "Home page", "hold page").await;
    ship.working("hold page").await;
    let before = ship.uses("list_tasks", json!({})).await["total"].as_u64().unwrap();

    let changed = ship
        .uses("set_task_model", json!({ "task": task, "model": "gpt-6", "effort": "high" }))
        .await;
    assert_eq!(changed["task"], json!(task));
    assert_eq!(changed["model"], "gpt-6");
    assert_eq!(changed["effort"], "high");
    assert_eq!(changed["changed"], true);
    assert!(changed["note"].as_str().unwrap().contains("next message"), "{changed}");

    let row = ship.core.workspace.chat(&task).unwrap().unwrap();
    assert_eq!(row.id, task, "the task keeps its id");
    let config = row.config.unwrap();
    assert_eq!(config.model.as_deref(), Some("gpt-6"));
    assert_eq!(config.reasoning, Some(ReasoningLevel::High));
    let after = ship.uses("list_tasks", json!({})).await;
    assert_eq!(after["total"].as_u64(), Some(before), "no new task appears");

    let same = ship
        .uses("set_task_model", json!({ "task": task, "model": "gpt-6", "effort": "high" }))
        .await;
    assert_eq!(same["changed"], false, "{same}");
    assert!(same["note"].as_str().unwrap().contains("already"), "{same}");

    let other_agent = ship
        .say(&format!(
            "use set_task_model {}",
            json!({ "task": task, "model": "claude-code/sonnet" })
        ))
        .await;
    assert!(
        other_agent.starts_with("refused")
            && other_agent.contains("continue_task")
            && other_agent.contains("start_task"),
        "{other_agent}"
    );

    let unknown = ship
        .say(&format!(
            "use set_task_model {}",
            json!({ "task": task, "model": "nonexistent" })
        ))
        .await;
    assert!(unknown.starts_with("refused"), "{unknown}");
    assert!(unknown.contains("gpt-5") && unknown.contains("gpt-6"), "{unknown}");
    assert_eq!(
        ship.core.workspace.chat(&task).unwrap().unwrap().config.unwrap().model.as_deref(),
        Some("gpt-6")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tasks_question_reaches_nemo_and_its_answer_goes_back() {
    let ship = Ship::new().await;
    let task = ship.start("site", "Paint", "ask").await;
    ship.until("the question", |s| s.told().iter().any(|(kind, _, body)| *kind == WakeKind::Question && body.contains("Which colour?")))
        .await;
    ship.uses(
        "answer_task",
        json!({ "task": task, "answers": [{ "question_id": "colour", "labels": ["Blue"] }] }),
    )
    .await;
    ship.until("the result", |s| s.told().iter().any(|(_, _, body)| body.contains("painted Blue"))).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_has_no_way_to_touch_code_whatever_it_calls() {
    let ship = Ship::new().await;
    ship.say("hello").await;
    let run = ship.stage.nemo.lock().unwrap()[0].clone();
    assert!(run.orchestrates());
    assert!(run.system_instructions.as_deref().is_some_and(|i| i.contains("at most two questions")));
    assert!(run.extra_mcp.is_empty());
    for tool in ["run_command", "create_chat", "install_plugin", "archive_chat", "mcp_call", "zeron_call"] {
        let said = ship.say(&format!("use {tool} {{\"command\":\"touch x\",\"tool\":\"run_command\"}}")).await;
        assert_eq!(said, format!("refused: unknown tool: {tool}"));
    }
    let engine = zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), ship.nemo.clone()));
    for (method, params) in [
        (methods::RUN_COMMAND, json!({ "command": "touch x" })),
        (methods::ANSWER_NEMO, json!({ "id": "x", "allow": true })),
        (methods::DELETE_WORKTREE, json!({ "repoPath": "/", "worktreePath": "/x" })),
        (methods::MUTATE, json!({ "op": "deleteChat", "chatId": "t" })),
        (methods::MUTATE, json!({ "op": "setChatArchived", "chatId": "t", "archived": true })),
    ] {
        assert!(engine.call(method, params).await.is_err(), "{method}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_brain_waits_for_the_next_conversation_which_keeps_the_tasks() {
    let ship = Ship::new().await;
    ship.start("site", "Home page", "hold page").await;
    ship.working("hold page").await;
    ship.brain(WORKER).await;
    assert_eq!(ship.open(false).await, ship.nemo, "the conversation goes on");
    let harness = |s: &Ship, chat: &str| s.core.workspace.chat(chat).unwrap().unwrap().config.unwrap().harness;
    assert_eq!(harness(&ship, &ship.nemo), BRAIN);

    let mut ship = ship;
    let old = ship.nemo.clone();
    ship.nemo = ship.open(true).await;
    assert_ne!(ship.nemo, old);
    assert_eq!(harness(&ship, &ship.nemo), WORKER);
    assert!(ship.core.workspace.chat(&old).unwrap().unwrap().archived);
    assert!(ship.stage.worked.lock().unwrap().len() == 1);
    ship.stage.open("page");
    ship.until("the new conversation is told", |s| s.told().iter().any(|(_, _, body)| body.contains("did hold page"))).await;

    let refused = ship
        .client
        .call(methods::SET_NEMO_BRAIN, json!({ "brain": { "harness": "opencode" } }))
        .await;
    assert!(refused.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_creates_lists_and_looks_after_bots_with_routines() {
    let ship = Ship::new().await;
    let created = ship
        .uses(
            "create_bot",
            json!({
                "name": "Scout",
                "mission": "Watch the site for changes.",
                "project": "site",
                "agent": "codex",
                "model": "gpt-5",
                "effort": "low",
                "face": "scout",
                "routines": [{
                    "instruction": "Check the homepage.",
                    "when": { "days": "weekdays", "at": "08:00" }
                }]
            }),
        )
        .await;
    let bot_id = created["id"].as_str().unwrap().to_owned();
    let bot_chat_id = ship.core.bots.bot(&bot_id).unwrap().chat_id;
    assert_eq!(created["name"], "Scout");
    assert_eq!(created["mission"], "Watch the site for changes.");
    assert_eq!(created["project"], "site");
    assert_eq!(created["agent"], "codex");
    assert_eq!(created["model"], "gpt-5");
    assert_eq!(created["effort"], "low");
    assert_eq!(created["paused"], false);
    assert_eq!(created["busy"], false);
    assert_eq!(created["routines"][0]["when"], "weekdays at 08:00");
    assert_eq!(created["routines"][0]["enabled"], true);
    assert!(created["routines"][0]["nextTime"].is_string(), "{created}");
    assert!(created["routines"][0]["lastOutcome"].is_null(), "{created}");

    let defaults = ship
        .uses(
            "create_bot",
            json!({ "name": "Deckhand", "mission": "Keep a watch on the notes." }),
        )
        .await;
    assert_eq!(defaults["agent"], "claude-code", "the same default as start_task");
    assert!(defaults["model"].is_null(), "the harness chooses its own default model");

    let listed = ship.uses("list_bots", json!({})).await;
    assert_eq!(listed["total"], 2, "{listed}");
    let scout = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bot| bot["id"] == bot_id.as_str())
        .unwrap();
    assert_eq!(scout["name"], "Scout");
    assert_eq!(scout["mission"], "Watch the site for changes.");
    assert_eq!(scout["project"], "site");
    assert_eq!(scout["agent"], "codex");
    assert_eq!(scout["model"], "gpt-5");
    assert_eq!(scout["routines"][0]["instruction"], "Check the homepage.");

    let changed = ship
        .uses(
            "change_bot",
            json!({ "bot": "sCoUt", "mission": "Watch releases and report them." }),
        )
        .await;
    assert_eq!(changed["mission"], "Watch releases and report them.");
    assert_eq!(changed["name"], "Scout");
    assert_eq!(changed["agent"], "codex");

    let paused = ship
        .uses("pause_bot", json!({ "bot": bot_id, "paused": true }))
        .await;
    assert_eq!(paused["paused"], true);
    let listed = ship.uses("list_bots", json!({})).await;
    let scout = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bot| bot["id"] == bot_id.as_str())
        .unwrap();
    assert_eq!(scout["paused"], true);
    ship.uses("pause_bot", json!({ "bot": bot_id, "paused": false })).await;

    let held = ship
        .uses(
            "message_bot",
            json!({ "bot": "scout", "text": "hold bot conversation" }),
        )
        .await;
    assert_eq!(held["delivery"], "sent", "{held}");
    ship.working("hold bot conversation").await;
    let listed = ship.uses("list_bots", json!({})).await;
    let scout = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bot| bot["id"] == bot_id.as_str())
        .unwrap();
    assert_eq!(scout["busy"], true, "a Bot in a turn is busy: {scout}");

    let queued = ship
        .uses(
            "message_bot",
            json!({ "bot": "scout", "text": "Please watch the changelog too." }),
        )
        .await;
    assert_eq!(queued["delivery"], "queued", "{queued}");
    assert_eq!(queued["busy"], true, "{queued}");
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(
        ship.stage
            .worked
            .lock()
            .unwrap()
            .iter()
            .all(|(body, _)| body != "Please watch the changelog too."),
        "a message for a busy Bot waits for its turn to end"
    );
    ship.stage.open("bot conversation");
    ship.working("Please watch the changelog too.").await;
    let prompt = ship
        .stage
        .prompts
        .lock()
        .unwrap()
        .iter()
        .find(|(_, prompt)| prompt.contains("Please watch the changelog too."))
        .unwrap()
        .1
        .clone();
    assert!(prompt.contains("Message from Helm chat Nemo"), "the Bot can tell it came through Nemo: {prompt}");

    ship.until("the Bot message ends", |s| {
        s.core
            .sessions
            .session_status(&bot_chat_id)
            .is_some_and(|session| session.status == SessionStatus::Idle)
    })
    .await;
    ship.uses(
        "run_routine",
        json!({ "bot": bot_id, "routine": "Check the homepage." }),
    )
    .await;
    ship.until("the Routine records its outcome", |s| {
        s.core
            .bots
            .list_routines(Some(&bot_id))
            .into_iter()
            .any(|routine| routine.last_run.is_some())
    })
    .await;
    let listed = ship.uses("list_bots", json!({})).await;
    let scout = listed["bots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bot| bot["id"] == bot_id.as_str())
        .unwrap();
    assert_eq!(scout["routines"][0]["lastOutcome"], "foundSomething", "{scout}");

    let routine_id = scout["routines"][0]["id"].as_str().unwrap().to_owned();
    let changed = ship
        .uses(
            "change_routine",
            json!({ "bot": bot_id, "routine": routine_id, "enabled": false }),
        )
        .await;
    assert_eq!(changed["routine"]["enabled"], false);
    ship.uses(
        "remove_routine",
        json!({ "bot": bot_id, "routine": routine_id }),
    )
    .await;
    assert!(ship.core.bots.list_routines(Some(&bot_id)).is_empty());

    let read = ship.uses("read_bot", json!({ "bot": "scout", "limit": 4 })).await;
    assert_eq!(read["bot"], bot_id.as_str());
    assert_eq!(read["name"], "Scout");
    assert!(read["messages"].as_array().is_some_and(|messages| !messages.is_empty()), "{read}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_routine_leaves_no_bot_behind() {
    let ship = Ship::new().await;
    let refused = ship
        .say(&format!(
            "use create_bot {}",
            json!({
                "name": "Scout",
                "mission": "Watch the site.",
                "routines": [{
                    "instruction": "Check too often.",
                    "when": { "every_minutes": 4 }
                }]
            })
        ))
        .await;
    assert!(
        refused.starts_with("refused") && refused.contains("at least every 5 minutes"),
        "{refused}"
    );
    assert!(ship.asked().is_empty(), "an invalid Routine asks nobody");
    let listed = ship.uses("list_bots", json!({})).await;
    assert_eq!(listed["total"], 0, "no half-made Bot stays behind: {listed}");

    let malformed = ship
        .say(&format!(
            "use create_bot {}",
            json!({
                "name": "Scout",
                "mission": "Watch the site.",
                "routines": [{
                    "instruction": "Check weekly.",
                    "when": { "days": "weekends", "at": "08:00" }
                }]
            })
        ))
        .await;
    assert!(
        malformed.starts_with("refused")
            && malformed.contains("days")
            && malformed.contains("weekdays"),
        "{malformed}"
    );
    assert_eq!(ship.uses("list_bots", json!({})).await["total"], 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ambiguous_bot_name_is_refused_with_its_candidates() {
    let ship = Ship::new().await;
    let first = ship
        .uses("create_bot", json!({ "name": "Scout", "mission": "Watch one project." }))
        .await;
    let second = ship
        .uses("create_bot", json!({ "name": "scout", "mission": "Watch another project." }))
        .await;
    let first_id = first["id"].as_str().unwrap();
    let second_id = second["id"].as_str().unwrap();
    let refused = ship
        .say(r#"use pause_bot {"bot":"sCoUt","paused":true}"#)
        .await;
    assert!(refused.starts_with("refused"), "{refused}");
    assert!(refused.contains(first_id) && refused.contains(second_id), "candidates missing: {refused}");

    let paused = ship
        .uses("pause_bot", json!({ "bot": first_id, "paused": true }))
        .await;
    assert_eq!(paused["paused"], true, "an id still resolves unambiguously");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_bot_waits_for_the_person_and_obeys_them() {
    let ship = Ship::new().await;
    let created = ship
        .uses("create_bot", json!({ "name": "Scout", "mission": "Watch the site." }))
        .await;
    let bot_id = created["id"].as_str().unwrap().to_owned();
    let chat_id = ship.core.bots.bot(&bot_id).unwrap().chat_id;

    let asked = ship.uses("delete_bot", json!({ "bot": bot_id })).await;
    assert_eq!(asked["deleted"], false, "{asked}");
    assert!(ship.core.bots.bot(&bot_id).is_some(), "nothing happens before the answer");
    let approval = ship.asked().pop().unwrap();
    assert_eq!(
        (approval.what, approval.target.as_str(), approval.title.as_str()),
        (Asking::DeleteBot, bot_id.as_str(), "Scout")
    );
    let replies_before = ship.said(&ship.nemo).len();
    ship.answer(&approval.id, false).await.unwrap();
    assert!(ship.core.bots.bot(&bot_id).is_some(), "a refusal leaves the Bot");
    ship.until("Nemo is told no", |s| {
        s.said(&s.nemo).len() > replies_before
            && !s.core.sessions.turn_in_flight(&s.nemo)
            && s.told()
                .iter()
                .any(|(_, _, body)| body.contains("may not delete the Bot"))
    })
    .await;

    ship.uses("delete_bot", json!({ "bot": "scout" })).await;
    let approval = ship.asked().pop().unwrap();
    assert_eq!(approval.what, Asking::DeleteBot);
    let answered = ship.answer(&approval.id, true).await.unwrap();
    assert_eq!(answered["done"], true, "{answered}");
    assert!(ship.core.bots.bot(&bot_id).is_none());
    assert!(ship.core.workspace.chat(&chat_id).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_frequent_routine_waits_for_the_person() {
    let ship = Ship::new().await;
    let frequent = json!({
        "name": "Scout",
        "mission": "Watch the site.",
        "routines": [{
            "instruction": "Check every ten minutes.",
            "when": { "every_minutes": 10 }
        }]
    });
    let asked = ship.uses("create_bot", frequent.clone()).await;
    assert_eq!(asked["created"], false, "{asked}");
    assert_eq!(ship.uses("list_bots", json!({})).await["total"], 0);
    let approval = ship.asked().pop().unwrap();
    assert_eq!(approval.what, Asking::FrequentRoutine);
    assert_eq!(approval.title, "Scout");
    assert!(approval.detail.as_deref().unwrap().contains("Every 10 minutes"), "{approval:?}");
    let replies_before = ship.said(&ship.nemo).len();
    ship.answer(&approval.id, false).await.unwrap();
    ship.until("Nemo is told the frequent Routine was refused", |s| {
        s.said(&s.nemo).len() > replies_before
            && !s.core.sessions.turn_in_flight(&s.nemo)
            && s.told()
                .iter()
                .any(|(_, _, body)| body.contains("may not run a Routine more often than every 30 minutes"))
    })
    .await;
    assert_eq!(ship.uses("list_bots", json!({})).await["total"], 0);

    ship.uses("create_bot", frequent).await;
    let approval = ship.asked().pop().unwrap();
    assert_eq!(approval.what, Asking::FrequentRoutine);
    let replies_before = ship.said(&ship.nemo).len();
    ship.answer(&approval.id, true).await.unwrap();
    ship.until("Nemo is told the frequent Routine was allowed", |s| {
        s.said(&s.nemo).len() > replies_before
            && !s.core.sessions.turn_in_flight(&s.nemo)
            && s.told()
                .iter()
                .any(|(_, _, body)| body.contains("agreed to run a Routine more often than every 30 minutes"))
    })
    .await;
    let listed = ship.uses("list_bots", json!({})).await;
    assert_eq!(listed["total"], 1, "{listed}");
    let bot_id = listed["bots"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(listed["bots"][0]["routines"][0]["when"], "every 10 minutes");

    let thirty = ship
        .uses(
            "add_routine",
            json!({ "bot": bot_id, "instruction": "Check every half hour.", "when": { "every_minutes": 30 } }),
        )
        .await;
    assert_eq!(thirty["routine"]["when"], "every 30 minutes", "{thirty}");
    let half_hour = thirty["routine"]["id"].as_str().unwrap().to_owned();
    assert!(ship.asked().is_empty(), "every 30 minutes needs no approval");

    let too_often = ship
        .uses(
            "add_routine",
            json!({ "bot": bot_id, "instruction": "Check every five minutes.", "when": { "every_minutes": 5 } }),
        )
        .await;
    assert!(too_often.get("note").is_some(), "{too_often}");
    assert_eq!(ship.core.bots.list_routines(Some(&bot_id)).len(), 2);
    let approval = ship.asked().pop().unwrap();
    assert_eq!(approval.what, Asking::FrequentRoutine);
    let replies_before_refusal = ship.said(&ship.nemo).len();
    let told_before_refusal = ship.told().len();
    ship.answer(&approval.id, false).await.unwrap();
    assert_eq!(ship.core.bots.list_routines(Some(&bot_id)).len(), 2);
    ship.until("Nemo is told the frequent add was refused", |s| {
        s.said(&s.nemo).len() > replies_before_refusal
            && !s.core.sessions.turn_in_flight(&s.nemo)
            && s.told().len() > told_before_refusal
            && s.told().last().is_some_and(|(_, _, body)| {
                body.contains("may not run a Routine more often than every 30 minutes")
            })
    })
    .await;

    let changed = ship
        .uses(
            "change_routine",
            json!({ "bot": bot_id, "routine": half_hour, "when": { "every_minutes": 10 } }),
        )
        .await;
    assert_eq!(changed["changed"], false, "{changed}");
    let approval = ship.asked().pop().unwrap();
    assert_eq!(approval.what, Asking::FrequentRoutine);
    ship.answer(&approval.id, false).await.unwrap();
    let half_hour = ship
        .core
        .bots
        .list_routines(Some(&bot_id))
        .into_iter()
        .find(|routine| routine.id == half_hour)
        .unwrap();
    assert_eq!(half_hour.when, zeron_proto::bots::When::Every { minutes: 30 });

    let often = ship
        .core
        .bots
        .list_routines(Some(&bot_id))
        .into_iter()
        .find(|routine| routine.when == zeron_proto::bots::When::Every { minutes: 10 })
        .unwrap();
    ship.core.bots.set_routine_enabled(&often.id, false, chrono::Utc::now()).unwrap();
    let nemo = zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), ship.nemo.clone()));
    nemo.call(methods::SET_ROUTINE_ENABLED, json!({ "routineId": often.id, "enabled": true })).await.unwrap();
    assert_eq!(ship.asked().pop().unwrap().what, Asking::FrequentRoutine);
    assert!(!ship.core.bots.list_routines(Some(&bot_id)).iter().any(|r| r.id == often.id && r.enabled));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_hears_bot_routine_outcomes_once_when_bots_finish_together() {
    let ship = Ship::new().await;
    let scout = ship
        .uses(
            "create_bot",
            json!({
                "name": "Scout",
                "mission": "Watch releases.",
                "routines": [{ "instruction": "Check releases.", "when": { "every_minutes": 60 } }]
            }),
        )
        .await;
    let keeper = ship
        .uses(
            "create_bot",
            json!({
                "name": "Keeper",
                "mission": "Watch issues.",
                "routines": [{ "instruction": "Check issues.", "when": { "every_minutes": 60 } }]
            }),
        )
        .await;
    let scout_id = scout["id"].as_str().unwrap().to_owned();
    let keeper_id = keeper["id"].as_str().unwrap().to_owned();

    ship.uses(
        "run_routine",
        json!({ "bot": scout_id, "routine": "Check releases." }),
    )
    .await;
    ship.uses(
        "run_routine",
        json!({ "bot": keeper_id, "routine": "Check issues." }),
    )
    .await;
    let replies_before_wake = ship.said(&ship.nemo).len();
    ship.until("both Routine outcomes are recorded", |s| {
        s.core.bots.list_routines(Some(&scout_id)).iter().all(|routine| routine.last_run.is_some())
            && s.core.bots.list_routines(Some(&keeper_id)).iter().all(|routine| routine.last_run.is_some())
    })
    .await;
    ship.until("Nemo hears both Bots together", |s| {
        s.told().iter().any(|(kind, titles, body)| {
            *kind == WakeKind::Results
                && titles.len() == 2
                && titles.iter().any(|title| title == "Scout")
                && titles.iter().any(|title| title == "Keeper")
                && body.contains("Check releases.")
                && body.contains("Check issues.")
                && body.contains("Tell the person in one sentence")
        })
    })
    .await;
    ship.until("Nemo finishes reporting the Bots", |s| {
        !s.core.sessions.turn_in_flight(&s.nemo) && s.said(&s.nemo).len() > replies_before_wake
    })
    .await;
    let told = ship.told();
    assert_eq!(told.len(), 1, "Bots ending together wake Nemo once: {told:?}");
    assert!(told[0].2.contains("status=\"found something\""), "{}", told[0].2);

    ship.uses(
        "add_routine",
        json!({
            "bot": scout_id,
            "instruction": "NOTHING_NEW_FOR_TEST check.",
            "when": { "every_minutes": 60 }
        }),
    )
    .await;
    ship.uses(
        "run_routine",
        json!({ "bot": scout_id, "routine": "NOTHING_NEW_FOR_TEST check." }),
    )
    .await;
    ship.until("the silent Routine records nothing new", |s| {
        s.core.bots.list_routines(Some(&scout_id)).iter().any(|routine| {
            routine.instruction == "NOTHING_NEW_FOR_TEST check."
                && routine.last_run.as_ref().is_some_and(|run| run.outcome == Outcome::NothingNew)
        })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(3_800)).await;
    assert_eq!(ship.told().len(), 1, "a Routine that finds nothing new stays quiet");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tasks_agent_cannot_manage_bots_or_routines() {
    let ship = Ship::new().await;
    let created = ship
        .uses(
            "create_bot",
            json!({
                "name": "Scout",
                "mission": "Watch the site.",
                "routines": [{ "instruction": "Check.", "when": { "every_minutes": 30 } }]
            }),
        )
        .await;
    let bot_id = created["id"].as_str().unwrap();
    let routine_id = created["routines"][0]["id"].as_str().unwrap();
    let task = zeron_rpc::memory_client(zeron_rpc::agent_service(
        ship.core.rpc_service(),
        "task-1".into(),
    ));
    for (method, params) in [
        (methods::LIST_BOTS, json!({})),
        (methods::WATCH_BOTS, json!({})),
        (methods::CREATE_BOT, json!({})),
        (methods::CHANGE_BOT, json!({})),
        (methods::SET_BOT_PAUSED, json!({})),
        (methods::DELETE_BOT, json!({ "botId": bot_id })),
        (methods::LIST_ROUTINES, json!({})),
        (methods::ADD_ROUTINE, json!({})),
        (methods::CHANGE_ROUTINE, json!({ "routineId": routine_id })),
        (methods::SET_ROUTINE_ENABLED, json!({ "routineId": routine_id, "enabled": false })),
        (methods::DELETE_ROUTINE, json!({ "routineId": routine_id })),
        (methods::RUN_ROUTINE_NOW, json!({ "routineId": routine_id })),
    ] {
        assert!(task.call(method, params).await.is_err(), "a task's agent used {method}");
    }
    assert!(ship.core.bots.bot(bot_id).is_some());
    assert_eq!(ship.core.bots.list_routines(Some(bot_id)).len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_conversation_survives_a_restart() {
    let ship = Ship::new().await;
    ship.say("hello").await;
    let Ship { dir, core, client, nemo, stage } = ship;
    drop(client);
    core.shutdown().await;
    drop(stage);
    drop(core);
    let stage = Arc::new(Stage::default());
    let mut core = None;
    for _ in 0..200 {
        let root = dir.path().canonicalize().unwrap();
        let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assemble(&root, &stage)));
        if let Ok(again) = again {
            core = Some(again);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let ship = Ship::board(dir, stage, core.expect("the engine starts again")).await;
    assert_eq!(ship.nemo, nemo);
    assert_eq!(ship.said(&nemo), ["aye"]);
    ship.say("still there?").await;
    assert_eq!(ship.said(&nemo).len(), 2);
}

/// What Nemo's agent could send the engine itself, past its tools.
fn raw(ship: &Ship) -> zeron_rpc::RpcClient {
    zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), ship.nemo.clone()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keeping_discarding_and_pushing_wait_for_the_person() {
    let ship = Ship::new().await;
    let site = ship.dir.path().canonicalize().unwrap().join("site");
    let task = ship.start("site", "Home page", "page").await;
    ship.until("it ends", |s| s.told().len() == 1).await;
    let place = ship.stage.worked.lock().unwrap()[0].1.clone();
    std::fs::write(place.join("index.html"), "hello").unwrap();

    ship.uses("keep_task", json!({ "task": task })).await;
    assert!(!site.join("index.html").exists(), "nothing happens before the person answers");
    let [asked] = ship.asked().try_into().unwrap();
    assert_eq!((asked.what, asked.target.as_str(), asked.title.as_str()), (Asking::Keep, task.as_str(), "Home page"));
    assert!(raw(&ship).call(methods::ANSWER_NEMO, json!({ "id": asked.id, "allow": true })).await.is_err());
    assert_eq!(ship.asked().len(), 1, "Nemo can't answer for the person");

    ship.answer(&asked.id, true).await.unwrap();
    assert!(site.join("index.html").exists());
    ship.until("Nemo is told", |s| s.told().iter().any(|(_, _, body)| body.contains("agreed to keep the work of"))).await;
    assert!(ship.answer(&asked.id, true).await.is_err(), "an answer counts once");

    let other = ship.start("site", "Dark theme", "theme").await;
    ship.until("it ends too", |s| s.told().len() == 3).await;
    ship.uses("discard_task", json!({ "task": other })).await;
    let place = ship.stage.worked.lock().unwrap()[1].1.clone();
    let [asked] = ship.asked().try_into().unwrap();
    ship.answer(&asked.id, false).await.unwrap();
    assert!(place.exists(), "refused: the work is still there");
    ship.until("Nemo is told no", |s| s.told().iter().any(|(_, _, body)| body.contains("may not discard"))).await;

    let remote = ship.dir.path().join("remote.git");
    git(ship.dir.path(), &["init", "-q", "--bare", "remote.git"]);
    git(&site, &["remote", "add", "origin", &remote.to_string_lossy()]);
    ship.uses("push_project", json!({ "project": "site" })).await;
    let [asked] = ship.asked().try_into().unwrap();
    assert_eq!(asked.what, Asking::Push);
    assert!(!remote.join("refs/heads/main").exists());
    let pushed = ship.answer(&asked.id, true).await.unwrap();
    assert_eq!(pushed["result"]["branch"], "main");
    git(&remote, &["rev-parse", "--verify", "refs/heads/main"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sixth_agent_waits_for_the_person() {
    let ship = Ship::new().await;
    for i in 0..5 {
        ship.start("site", &format!("Task {i}"), &format!("hold {i}")).await;
        ship.working(&format!("hold {i}")).await;
    }
    let sixth = ship.start("site", "Sixth", "hold 6").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(ship.stage.worked.lock().unwrap().iter().all(|(body, _)| body != "hold 6"));
    let [asked] = ship.asked().try_into().unwrap();
    assert_eq!((asked.what, asked.target.as_str(), asked.detail.as_deref()), (Asking::Start, sixth.as_str(), Some("hold 6")));
    ship.answer(&asked.id, true).await.unwrap();
    ship.working("hold 6").await;

    let seventh = ship.start("site", "Seventh", "hold 7").await;
    let [asked] = ship.asked().try_into().unwrap();
    ship.answer(&asked.id, false).await.unwrap();
    assert!(ship.core.workspace.chat(&seventh).unwrap().unwrap().archived, "what never ran doesn't linger");
    assert!(ship.stage.worked.lock().unwrap().iter().all(|(body, _)| body != "hold 7"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_persons_own_tasks_are_read_but_not_touched_unless_named() {
    let ship = Ship::new().await;
    ship.persons("mine", "Fix the build", "hold mine").await;
    let read = ship.uses("read_task", json!({ "task": "mine" })).await;
    assert!(read.to_string().contains("hold mine"), "{read}");

    ship.say("hello").await;
    let engine = raw(&ship);
    for (command, what) in [
        (json!({ "kind": "interrupt" }), Asking::Stop),
        (json!({ "kind": "steer", "prompt": "do something else", "messageId": "m" }), Asking::Message),
    ] {
        let said = engine
            .call(methods::QUEUE_COMMAND, json!({ "chatId": "mine", "command": command }))
            .await
            .unwrap();
        assert_eq!(said["asked"]["what"], json!(what), "{said}");
    }
    engine.call(methods::MUTATE, json!({ "op": "renameChat", "chatId": "mine", "title": "Nemo's now" })).await.unwrap();
    assert!(
        engine
            .call(methods::MUTATE, json!({ "op": "createChat", "chatId": "mine", "config": { "harness": "codex" } }))
            .await
            .is_err(),
        "creating it again doesn't make it Nemo's"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(ship.status("mine"), Some(SessionStatus::Working));
    assert_eq!(ship.core.workspace.chat("mine").unwrap().unwrap().title.as_deref(), Some("Fix the build"));
    assert_eq!(ship.asked().len(), 3);

    // The person names it, in the same words Nemo's scripted brain acts on.
    let stopped = ship.uses("stop_task", json!({ "task": "Fix the build" })).await;
    assert_eq!(stopped["stopped"], true);
    assert_eq!(ship.status("mine"), Some(SessionStatus::Idle));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_out_of_quota_pauses_until_the_person_has_another_agent_take_over() {
    let ship = Ship::new().await;
    ship.stage.dry.lock().unwrap().push(WORKER);
    let task = ship.start("site", "Home page", "make the page").await;
    ship.until("Nemo is told", |s| s.told().len() == 1).await;
    let told = ship.told()[0].2.clone();
    assert!(told.contains("paused: its subscription ran out") && told.contains("continue_task"), "{told}");
    let listed = ship.uses("list_tasks", json!({})).await;
    assert_eq!(listed["tasks"][0]["pausedForQuota"], true, "{listed}");

    tokio::time::sleep(Duration::from_millis(400)).await;
    let place = ship.stage.worked.lock().unwrap()[0].1.clone();
    assert_eq!(ship.stage.worked.lock().unwrap().len(), 1, "nothing goes on by itself");
    assert_eq!(ship.core.workspace.chat(&task).unwrap().unwrap().config.unwrap().harness, WORKER);
    assert!(place.exists(), "its worktree is kept");
    let paused = ship.client.call(methods::PAUSED_TASK, json!({ "chatId": task })).await.unwrap();
    assert_eq!((&paused["harness"], &paused["backAt"]), (&json!("codex"), &Value::Null), "{paused}");
    let said = ship.say(&format!("use continue_task {}", json!({ "task": task, "when": "later" }))).await;
    assert!(said.contains("doesn't know when"), "{said}");

    ship.uses("continue_task", json!({ "task": task, "when": "now", "agent": "claude-code" })).await;
    ship.until("the other agent's work is told", |s| s.told().len() == 2).await;
    let (agent, prompt) = ship.stage.prompts.lock().unwrap().last().unwrap().clone();
    assert_eq!(agent, BRAIN);
    assert!(prompt.contains("make the page") && prompt.contains("you take over"), "it is handed what came before: {prompt}");
    assert_eq!(ship.stage.worked.lock().unwrap().last().unwrap().1, place, "in the same worktree");
    assert_eq!(ship.core.workspace.chat(&task).unwrap().unwrap().config.unwrap().harness, BRAIN);
    assert!(!ship.told()[1].2.contains("paused:"));
    let paused = ship.client.call(methods::PAUSED_TASK, json!({ "chatId": task })).await.unwrap();
    assert!(paused.is_null(), "{paused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_paused_task_goes_on_by_itself_only_once_told_to_wait() {
    let ship = Ship::new().await;
    ship.stage.dry.lock().unwrap().push(WORKER);
    ship.persons("mine", "Fix the build", "fix it").await;
    ship.until("it pauses", |s| {
        s.core.sessions.session_status("mine").is_some_and(|row| row.paused_for_quota())
    })
    .await;
    let go_on = |more: Value| {
        let mut params = json!({ "chatId": "mine" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ship.client.call(methods::CONTINUE_TASK, params)
    };
    let itself = zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), "mine".into()));
    assert!(itself.call(methods::CONTINUE_TASK, json!({ "chatId": "mine", "when": "now" })).await.is_err());

    let soon = || chrono::Utc::now() + chrono::Duration::milliseconds(500);
    // Far enough ahead for a slow computer to read the accounts before it comes.
    let later = chrono::Utc::now() + chrono::Duration::seconds(5);
    let waits = go_on(json!({ "when": "later", "at": later })).await.unwrap();
    assert!(waits["waitsUntil"].is_string(), "{waits}");
    let waits = go_on(json!({ "when": "never" })).await.unwrap();
    assert!(waits["waitsUntil"].is_null(), "{waits}");
    tokio::time::sleep((later - chrono::Utc::now()).to_std().unwrap_or_default() + Duration::from_millis(400)).await;
    assert_eq!(ship.stage.worked.lock().unwrap().len(), 1, "a wait that was given up starts nothing");

    ship.stage.dry.lock().unwrap().clear();
    go_on(json!({ "when": "later", "at": soon() })).await.unwrap();
    ship.until("it goes on", |s| s.stage.worked.lock().unwrap().len() == 2).await;
    assert_eq!(ship.stage.prompts.lock().unwrap()[1].0, WORKER, "with its own agent");
    ship.until("it ends", |s| s.status("mine") == Some(SessionStatus::Idle)).await;
    assert!(go_on(json!({ "when": "now" })).await.is_err(), "it isn't paused any more");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_nemo_remembers_opens_the_next_conversation_and_stays_the_persons() {
    let ship = Ship::new().await;
    let told = |ship: &Ship| ship.stage.nemo.lock().unwrap().last().unwrap().system_instructions.clone().unwrap();
    ship.say("hello").await;
    assert!(told(&ship).contains("You remember nothing yet."));
    ship.uses("remember", json!({ "text": "Prefers dark themes" })).await;
    ship.uses("remember", json!({ "project": "site", "text": "Uses pnpm" })).await;
    let refused = ship.say(&format!("use remember {}", json!({ "text": "My password is hunter2" }))).await;
    assert!(refused.contains("never written to memory"), "{refused}");
    ship.say("still there?").await;
    assert!(!told(&ship).contains("Uses pnpm"), "a conversation keeps what it began with");
    let read = ship.uses("read_memory", json!({})).await;
    assert!(read.to_string().contains("Uses pnpm") && read["memory"][1]["project"] == "site", "{read}");
    assert!(!read.to_string().contains("hunter2"));

    let files = ship.client.call(methods::NEMO_MEMORY, json!({})).await.unwrap();
    let preferences = Path::new(files[0]["folder"].as_str().unwrap()).join(files[0]["file"].as_str().unwrap());
    std::fs::write(&preferences, "- Prefers light themes\n").unwrap();
    let task = zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), "mine".into()));
    for method in [methods::NEMO_MEMORY, methods::REMEMBER, methods::DELETE_NEMO_MEMORY] {
        assert!(task.call(method, json!({ "text": "Prefers dark themes" })).await.is_err(), "{method}");
    }
    assert!(raw(&ship).call(methods::DELETE_NEMO_MEMORY, json!({})).await.is_err(), "Nemo deletes no file");

    let mut ship = ship;
    ship.nemo = ship.open(true).await;
    ship.say("hello again").await;
    let now = told(&ship);
    assert!(now.contains("Prefers light themes") && !now.contains("Prefers dark themes") && now.contains("Uses pnpm"), "{now}");

    let left = ship.client.call(methods::DELETE_NEMO_MEMORY, json!({ "projectId": "site" })).await.unwrap();
    assert_eq!(left.as_array().unwrap().len(), 1, "{left}");
    ship.client.call(methods::DELETE_NEMO_MEMORY, json!({})).await.unwrap();
    assert!(!preferences.exists());
}

fn serving(ship: &Ship, task: &str, folder: &Path) {
    let listener = zeron_preview::discovery::Listener {
        pid: 4242,
        parent: 1,
        cwd: folder.to_owned(),
        args: vec!["vite".into()],
        started_at: 1,
        address: ([127, 0, 0, 1], 5173).into(),
        zeron_owned: true,
        origin: None,
        chat_id: Some(task.to_owned()),
        signing_in: false,
        test_run: false,
    };
    ship.core.previews.catalog().replace_local(vec![(folder.to_owned(), listener)]).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nemo_shows_files_changes_pages_and_previews_and_a_finished_task_its_own() {
    let ship = Ship::new().await;
    let task = ship.start("site", "Home page", "hold page").await;
    ship.working("hold page").await;
    let folder = ship.stage.worked.lock().unwrap()[0].1.clone();
    std::fs::write(folder.join("index.html"), "hello").unwrap();
    std::fs::write(ship.dir.path().join("secret"), "x").unwrap();

    let nobody = ship.say(&format!("use show {}", json!({ "what": "changes", "task": task }))).await;
    assert!(nobody.contains("window isn't open"), "{nobody}");

    let mut shown = ship.client.subscribe(methods::WATCH_SHOWN, json!({})).await.unwrap();
    let agent = raw(&ship);
    let changes = json!({ "what": "changes", "chatId": task });
    let first = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let _ = agent.call(methods::SHOW_PERSON, changes.clone()).await;
            if let Ok(first) = tokio::time::timeout(Duration::from_millis(200), shown.recv()).await {
                return first.unwrap();
            }
        }
    })
    .await
    .unwrap();
    assert_eq!((&first["what"], &first["task"], &first["byNemo"]), (&json!("changes"), &json!(task), &json!(true)));
    while tokio::time::timeout(Duration::from_millis(200), shown.recv()).await.is_ok() {}

    ship.uses("show", json!({ "what": "file", "task": "Home page", "path": "index.html", "line": 1 })).await;
    let file = shown.recv().await.unwrap();
    assert_eq!((&file["path"], &file["line"]), (&json!("index.html"), &json!(1)));
    let outside = ship.dir.path().join("secret");
    for path in ["../secret", "nowhere.txt", ".", outside.to_str().unwrap()] {
        let said = ship.say(&format!("use show {}", json!({ "what": "file", "task": task, "path": path }))).await;
        assert!(said.contains("no such file"), "{path}: {said}");
    }

    ship.uses("show", json!({ "what": "page", "title": "The plan", "html": "<p>north</p>" })).await;
    let page = shown.recv().await.unwrap();
    assert_eq!((&page["title"], &page["task"]), (&json!("The plan"), &Value::Null));
    assert!(page["url"].as_str().unwrap().contains(".shown.localhost:"), "{page}");

    let none = ship.say(&format!("use show {}", json!({ "what": "preview", "task": task }))).await;
    assert!(none.contains("no preview"), "{none}");
    serving(&ship, &task, &folder);
    ship.uses("show", json!({ "what": "preview", "task": task })).await;
    let preview = shown.recv().await.unwrap();
    assert_eq!(preview["finished"], false);

    ship.stage.open("page");
    let finished = tokio::time::timeout(Duration::from_secs(20), shown.recv()).await.unwrap().unwrap();
    assert_eq!((&finished["finished"], &finished["url"], &finished["task"]), (&json!(true), &preview["url"], &json!(task)));

    let other = zeron_rpc::memory_client(zeron_rpc::agent_service(ship.core.rpc_service(), task.clone()));
    assert!(other.call(methods::SHOW_PERSON, changes).await.is_err(), "a task's agent opens nothing");
    for method in [methods::WATCH_SHOWN, methods::NEW_PLUGIN, methods::SET_PLUGIN_OFF, methods::CALL_PLUGIN_TOOL] {
        assert!(raw(&ship).call(method, json!({})).await.is_err(), "{method}");
    }
}
