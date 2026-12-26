//! A due Routine runs through a Bot's one conversation with a scripted agent.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::{Value, json};
use zeron_doc::{MessagePart, MessageRole};
use zeron_engine::{EngineCore, HarnessRegistry};
use zeron_harness::{Harness, HarnessError, RunControls};
use zeron_proto::bots::{Outcome, When};
use zeron_proto::{
    AgentEvent, DoneStatus, HarnessId, Model, ReasoningLevel, RunRequest, SteeringMode,
};
use zeron_rpc::{Caller, RpcReply, RpcService, methods, with_caller};

#[derive(Default)]
struct Stage {
    requests: Mutex<Vec<RunRequest>>,
}

struct Scripted {
    stage: Arc<Stage>,
}

/// An agent that never asks before it acts.
struct Bold;

#[async_trait]
impl Harness for Bold {
    fn id(&self) -> HarnessId {
        HarnessId::Pi
    }

    fn display_name(&self) -> &str {
        "Bold"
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
        Ok(Vec::new())
    }

    async fn run(
        &self,
        _: RunRequest,
        _: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        unreachable!("a Bot never runs on it")
    }
}

#[async_trait]
impl Harness for Scripted {
    fn id(&self) -> HarnessId {
        HarnessId::Codex
    }

    fn display_name(&self) -> &str {
        "Scripted Bot agent"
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

    fn deterministic_turn_end(&self) -> bool {
        true
    }

    fn access_modes(&self) -> &[zeron_proto::AccessMode] {
        &[zeron_proto::AccessMode::Supervised]
    }

    async fn models(&self) -> Result<Vec<Model>, HarnessError> {
        Ok(Vec::new())
    }

    async fn run(
        &self,
        request: RunRequest,
        _: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        self.stage.requests.lock().unwrap().push(request);
        Ok(futures::stream::iter(vec![
            Ok(AgentEvent::TextDelta {
                text: "Found a new pull request.".into(),
            }),
            Ok(AgentEvent::Done {
                status: DoneStatus::Completed,
                result: None,
                error: None,
                session_id: Some("bot-scripted".into()),
            }),
        ])
        .boxed())
    }
}

fn value(reply: RpcReply) -> Value {
    match reply {
        RpcReply::Value(value) => value,
        RpcReply::Stream(_) => panic!("expected a value"),
    }
}

fn failure(reply: Result<RpcReply, zeron_rpc::RpcError>) -> String {
    match reply {
        Ok(_) => panic!("expected the call to be refused"),
        Err(error) => error.to_string(),
    }
}

fn message_text(entry: &zeron_doc::SessionMessageEntry) -> String {
    entry
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn a_due_routine_runs_in_the_bots_conversation_and_records_its_outcome() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = project.canonicalize().unwrap();

    let stage = Arc::new(Stage::default());
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(Scripted {
        stage: Arc::clone(&stage),
    }));
    let core = EngineCore::assemble(
        &temp.path().join("data"),
        Arc::new(registry),
        HarnessId::Codex,
    )
    .unwrap();
    core.sessions.set_no_ipc_port();
    core.workspace
        .create_space(
            "project",
            &core.device_id,
            &project.to_string_lossy(),
            Some("Project".into()),
            true,
        )
        .unwrap();
    let rpc = core.rpc_service();

    let bot = value(
        rpc.handle(
            methods::CREATE_BOT,
            json!({
                "name": "Scout",
                "face": "scout",
                "mission": "Watch changes and tell the person what matters.",
                "projectId": "project",
                "harness": "codex"
            }),
        )
        .await
        .unwrap(),
    );
    let bot_id = bot["id"].as_str().unwrap();
    let chat_id = bot["chatId"].as_str().unwrap();

    let refused = with_caller(
        Caller::Agent {
            chat: Some(chat_id.to_owned()),
        },
        rpc.handle(
            methods::BOT_READ_PAGE,
            json!({ "url": "ftp://example.com/page" }),
        ),
    )
    .await;
    assert!(failure(refused).contains("http and https"));
    let refused = with_caller(
        Caller::Agent {
            chat: Some(chat_id.to_owned()),
        },
        rpc.handle(
            methods::BOT_READ_PAGE,
            json!({ "url": "http://127.0.0.1/" }),
        ),
    )
    .await;
    assert!(failure(refused).contains("public internet"));
    let refused = with_caller(
        Caller::Agent {
            chat: Some("task-1".into()),
        },
        rpc.handle(
            methods::BOT_READ_PAGE,
            json!({ "url": "https://example.com/" }),
        ),
    )
    .await;
    assert!(failure(refused).contains("only to a Bot"));

    let routine = value(
        rpc.handle(
            methods::ADD_ROUTINE,
            json!({
                "botId": bot_id,
                "instruction": "Check for new pull requests.",
                "when": { "kind": "every", "minutes": 5 },
                "enabled": true
            }),
        )
        .await
        .unwrap(),
    );
    let routine_id = routine["id"].as_str().unwrap();

    let mut wider = core.workspace.chat_config(chat_id).unwrap();
    wider.access = zeron_proto::AccessMode::FullAccess;
    wider.sandbox = zeron_proto::SandboxLevel::DangerFullAccess;
    value(
        rpc.handle(
            methods::MUTATE,
            json!({ "op": "setChatConfig", "chatId": chat_id, "config": wider }),
        )
        .await
        .unwrap(),
    );
    let kept = core.workspace.chat_config(chat_id).unwrap();
    assert_eq!((kept.sandbox, kept.access), zeron_proto::bots::BOT_ACCESS);
    // As a row written by an older Helm would be.
    let mut row = core.workspace.chat(chat_id).unwrap().unwrap();
    row.config = Some(wider);
    core.workspace.import_chat_row(&row).unwrap();

    let mut changes = core.bots.watch();
    changes.borrow_and_update();

    value(
        rpc.handle(methods::RUN_ROUTINE_NOW, json!({ "routineId": routine_id }))
            .await
            .unwrap(),
    );
    let snapshot = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let snapshot = changes.borrow_and_update().clone();
            if snapshot
                .routines
                .iter()
                .any(|routine| routine.last_run.is_some())
            {
                return snapshot;
            }
            changes.changed().await.unwrap();
        }
    })
    .await
    .expect("the due Routine runs");
    let routine = snapshot
        .routines
        .iter()
        .find(|routine| routine.id == routine_id)
        .unwrap();
    let last = routine.last_run.as_ref().unwrap();
    assert_eq!(last.outcome, Outcome::FoundSomething);
    assert!(routine.next_at > last.at);
    assert_eq!(routine.when, When::Every { minutes: 5 });

    let requests = stage.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        (request.sandbox, request.access),
        zeron_proto::bots::BOT_ACCESS,
        "whatever its conversation's row says"
    );
    assert!(request.prompt.starts_with("[Helm routine]"));
    assert!(request.prompt.contains("This is Helm, not the person."));
    assert!(request.prompt.contains("Check for new pull requests."));
    assert_eq!(
        request.env.get(zeron_proto::bots::BOT_ENV).map(String::as_str),
        Some("1"),
        "a Bot's run is marked for its harness"
    );
    let instructions = request.system_instructions.as_deref().unwrap();
    assert!(instructions.contains("You are Scout"));
    assert!(instructions.contains("Watch changes and tell the person what matters."));
    assert!(instructions.contains("exactly `(nothing new)`"));
    assert!(instructions.contains("exactly `(waiting for you)`"));
    assert!(instructions.contains("You remember nothing yet."));
    assert!(instructions.contains("`read_page` reads public web pages"));
    assert!(instructions.contains("built-in web search"));
    assert!(instructions.contains("never try to reach the web through the shell"));
    assert!(request.extra_mcp.is_empty(), "Bots get no external MCP servers");
    if let Some(mcp) = &request.mcp {
        assert_eq!(
            mcp.env.get("HELM_ADE_RESTRICT_EXTERNAL_POOL").map(String::as_str),
            Some("1"),
            "a Bot's MCP bridge refuses the external server pool",
        );
    }

    let entries = core
        .doc_host
        .open(chat_id)
        .unwrap()
        .doc()
        .read_entries()
        .unwrap();
    let user: Vec<String> = entries
        .iter()
        .filter(|entry| entry.role == MessageRole::User)
        .map(message_text)
        .collect();
    let assistant: Vec<String> = entries
        .iter()
        .filter(|entry| entry.role == MessageRole::Assistant)
        .map(message_text)
        .collect();
    assert!(
        user.iter()
            .any(|text| text.contains("This is Helm, not the person."))
    );
    assert!(
        assistant
            .iter()
            .any(|text| text == "Found a new pull request.")
    );

    let chat = core.workspace.chat(chat_id).unwrap().unwrap();
    assert!(
        !chat.is_top_level(),
        "a Bot's conversation is not listed as a Task"
    );
    assert!(
        core.workspace
            .read_chats()
            .unwrap()
            .into_iter()
            .filter(|chat| chat.is_top_level())
            .all(|chat| chat.id != chat_id)
    );

    core.shutdown().await;
}

#[tokio::test]
async fn a_projectless_bot_runs_in_its_scratch_folder() {
    let temp = tempfile::tempdir().unwrap();
    let stage = Arc::new(Stage::default());
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(Scripted {
        stage: Arc::clone(&stage),
    }));
    let core = EngineCore::assemble(
        &temp.path().join("data"),
        Arc::new(registry),
        HarnessId::Codex,
    )
    .unwrap();
    core.sessions.set_no_ipc_port();
    let rpc = core.rpc_service();
    let bot = value(
        rpc.handle(
            methods::CREATE_BOT,
            json!({
                "name": "Scout",
                "face": "scout",
                "mission": "Watch changes and tell the person what matters.",
                "harness": "codex"
            }),
        )
        .await
        .unwrap(),
    );
    let bot_id = bot["id"].as_str().unwrap();
    let chat_id = bot["chatId"].as_str().unwrap();
    let routine = value(
        rpc.handle(
            methods::ADD_ROUTINE,
            json!({
                "botId": bot_id,
                "instruction": "Check.",
                "when": { "kind": "every", "minutes": 5 },
                "enabled": true
            }),
        )
        .await
        .unwrap(),
    );
    let routine_id = routine["id"].as_str().unwrap();
    let mut changes = core.bots.watch();
    changes.borrow_and_update();
    value(
        rpc.handle(methods::RUN_ROUTINE_NOW, json!({ "routineId": routine_id }))
            .await
            .unwrap(),
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let snapshot = changes.borrow_and_update().clone();
            if snapshot.routines.iter().any(|routine| routine.last_run.is_some()) {
                return snapshot;
            }
            changes.changed().await.unwrap();
        }
    })
    .await
    .expect("the projectless Routine runs");

    let requests = stage.requests.lock().unwrap();
    let request = &requests[0];
    let cwd = std::path::Path::new(&request.cwd);
    let scratch_root = temp.path().join("data").join("scratch");
    assert!(
        cwd.starts_with(&scratch_root),
        "{} isn't in {}",
        cwd.display(),
        scratch_root.display()
    );
    assert!(cwd.is_dir(), "the scratch folder exists");
    let excludes = std::fs::read_to_string(
        request
            .env
            .get("RIPGREP_CONFIG_PATH")
            .expect("Bot ripgrep exclusions"),
    )
    .unwrap();
    for rule in ["--iglob=!.env", "--iglob=!.env.*", "--iglob=!*.pem", "--iglob=!*.key"] {
        assert!(excludes.lines().any(|line| line == rule), "{rule}: {excludes}");
    }
    let chat = core.workspace.chat(chat_id).unwrap().unwrap();
    let virtual_cwd = chat.cwd.as_deref().unwrap();
    assert!(zeron_proto::projectless::is_scratch_cwd(virtual_cwd), "{virtual_cwd}");
    assert_eq!(
        virtual_cwd.rsplit('/').next(),
        cwd.file_name().and_then(|name| name.to_str())
    );
    core.shutdown().await;
}

#[tokio::test]
async fn the_person_reads_and_removes_a_bots_memory() {
    let temp = tempfile::tempdir().unwrap();
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(Scripted {
        stage: Arc::new(Stage::default()),
    }));
    let core = EngineCore::assemble(
        &temp.path().join("data"),
        Arc::new(registry),
        HarnessId::Codex,
    )
    .unwrap();
    core.sessions.set_no_ipc_port();
    let rpc = core.rpc_service();
    let bot = value(
        rpc.handle(
            methods::CREATE_BOT,
            json!({
                "name": "Scout",
                "face": "veille",
                "mission": "Watch changes and tell the person what matters.",
                "harness": "codex"
            }),
        )
        .await
        .unwrap(),
    );
    let bot_id = bot["id"].as_str().unwrap();
    let chat_id = bot["chatId"].as_str().unwrap();

    core.bots
        .remember_for_chat(chat_id, "Prefers short summaries")
        .unwrap();
    core.bots
        .remember_for_chat(chat_id, "Ignores Codex release notes")
        .unwrap();

    let read = value(
        rpc.handle(methods::BOT_MEMORY, json!({ "botId": bot_id }))
            .await
            .unwrap(),
    );
    assert_eq!(
        read["lines"],
        json!(["Prefers short summaries", "Ignores Codex release notes"])
    );

    let removed = value(
        rpc.handle(
            methods::BOT_MEMORY,
            json!({ "botId": bot_id, "forget": "Ignores Codex release notes" }),
        )
        .await
        .unwrap(),
    );
    assert_eq!(removed["lines"], json!(["Prefers short summaries"]));
    core.shutdown().await;
}

#[tokio::test]
async fn a_bot_is_never_given_an_agent_that_cannot_ask() {
    let temp = tempfile::tempdir().unwrap();
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(Scripted {
        stage: Arc::default(),
    }));
    registry.register(Arc::new(Bold));
    let core = EngineCore::assemble(
        &temp.path().join("data"),
        Arc::new(registry),
        HarnessId::Codex,
    )
    .unwrap();
    core.sessions.set_no_ipc_port();
    let rpc = core.rpc_service();
    let scout = |harness: &str| json!({ "name": "Scout", "face": "scout", "mission": "Watch.", "harness": harness });
    assert!(failure(rpc.handle(methods::CREATE_BOT, scout("pi")).await).contains("can't ask"));
    let bot = value(rpc.handle(methods::CREATE_BOT, scout("codex")).await.unwrap());
    let mut change = scout("pi");
    change["botId"] = bot["id"].clone();
    assert!(failure(rpc.handle(methods::CHANGE_BOT, change).await).contains("can't ask"));
    core.shutdown().await;
}
