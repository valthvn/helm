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
use zeron_proto::delegation::wake_notice;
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

async fn play(stage: &Stage, request: &RunRequest, controls: &mut RunControls) -> Result<String, DoneStatus> {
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
    stage.worked.lock().unwrap().push((body.clone(), PathBuf::from(&request.cwd)));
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
    async fn models(&self) -> Result<Vec<Model>, HarnessError> {
        Ok(vec![])
    }
    async fn run(
        &self,
        request: RunRequest,
        mut controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        let (tx, rx) = mpsc::channel(16);
        let stage = self.stage.clone();
        tokio::spawn(async move {
            let status = match play(&stage, &request, &mut controls).await {
                Ok(text) => {
                    let _ = tx.send(Ok(AgentEvent::TextDelta { text })).await;
                    DoneStatus::Completed
                }
                Err(status) => status,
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
        (methods::KEEP_TASK, json!({ "chatId": "t" })),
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
