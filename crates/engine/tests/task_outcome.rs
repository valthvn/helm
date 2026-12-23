//! A task from its first message to what the person does with its work.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::{Value, json};

use zeron_doc::{MessageRole, MessageStatus, SessionCommandPayload};
use zeron_engine::{EngineCore, HarnessRegistry};
use zeron_harness::{Harness, HarnessError, RunControls};
use zeron_proto::{
    AgentEvent, DoneStatus, HarnessId, Model, ReasoningLevel, RunRequest, SandboxLevel,
    SteeringMode, WorktreeSpec,
};
use zeron_rpc::methods;

/// Writes what it is told into `work.txt` of the folder it works in; "wait" keeps it working.
struct Writer;

#[async_trait]
impl Harness for Writer {
    fn id(&self) -> HarnessId {
        HarnessId::Mock
    }
    fn display_name(&self) -> &str {
        "Writer"
    }
    fn supports_steering(&self) -> bool {
        false
    }
    fn steering_mode(&self) -> SteeringMode {
        SteeringMode::TurnBoundary
    }
    fn reasoning_levels(&self) -> &[ReasoningLevel] {
        &[ReasoningLevel::Medium]
    }
    async fn models(&self) -> Result<Vec<Model>, HarnessError> {
        Ok(vec![])
    }
    async fn run(
        &self,
        request: RunRequest,
        _controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        std::fs::write(Path::new(&request.cwd).join("work.txt"), &request.prompt).unwrap();
        let started = futures::stream::iter([Ok(AgentEvent::SessionStarted {
            harness: HarnessId::Mock,
            model: "mock-1".into(),
            tools: vec![],
            cwd: request.cwd.clone(),
            session_id: "sess".into(),
            assistant_message_id: format!("a-{}", request.prompt),
        })]);
        if request.prompt == "wait" {
            return Ok(started.chain(futures::stream::pending()).boxed());
        }
        let rest = futures::stream::iter([
            Ok(AgentEvent::TextDelta { text: "done".into() }),
            Ok(AgentEvent::Done {
                status: DoneStatus::Completed,
                result: None,
                error: None,
                session_id: Some("sess".into()),
            }),
        ]);
        Ok(started.chain(rest).boxed())
    }
}

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(cwd).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

async fn wait_for(mut done: impl FnMut() -> bool, what: &str) {
    for _ in 0..1500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    panic!("timed out waiting for {what}");
}

struct Place {
    _dir: tempfile::TempDir,
    core: EngineCore,
    client: zeron_rpc::RpcClient,
    project: PathBuf,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        git(&project, &["init", "-q", "-b", "main"]);
        git(&project, &["config", "user.email", "t@example.test"]);
        git(&project, &["config", "user.name", "Test"]);
        std::fs::write(project.join("README.md"), "hello\n").unwrap();
        git(&project, &["add", "."]);
        git(&project, &["commit", "-qm", "init"]);
        let registry = HarnessRegistry::new();
        registry.register(Arc::new(Writer));
        let core = EngineCore::assemble(&root.join("data"), Arc::new(registry), HarnessId::Mock).unwrap();
        core.workspace
            .create_space("space", &core.device_id, &project.to_string_lossy(), Some("Project".into()), true)
            .unwrap();
        let client = zeron_rpc::memory_client(core.rpc_service());
        Self { _dir: dir, core, client, project }
    }

    async fn call(&self, method: &str, chat: &str) -> Result<Value, String> {
        self.client.call(method, json!({ "chatId": chat })).await.map_err(|e| e.to_string())
    }

    fn replies(&self, chat: &str) -> usize {
        let entries = self.core.doc_host.open(chat).unwrap().doc().read_entries().unwrap();
        entries
            .iter()
            .filter(|e| e.role == MessageRole::Assistant && e.status == Some(MessageStatus::Complete))
            .count()
    }

    fn cwd(&self, chat: &str) -> PathBuf {
        self.core.workspace.chat(chat).unwrap().unwrap().cwd.unwrap_or_default().into()
    }

    fn send(&self, chat: &str, prompt: &str, first: bool) {
        let project = self.project.to_string_lossy().into_owned();
        let request = RunRequest {
            mcp: None,
            prompt: prompt.into(),
            harness: None,
            model: None,
            reasoning: None,
            model_options: Default::default(),
            cwd: if first { project.clone() } else { self.cwd(chat).to_string_lossy().into_owned() },
            sandbox: SandboxLevel::WorkspaceWrite,
            auto_approve: true,
            access: Default::default(),
            plan: false,
            code_mode: false,
            zeron_mcp_only: false,
            attachments: Vec::new(),
            resume: None,
            worktree: first.then(|| WorktreeSpec {
                repo_path: project,
                base: "main".into(),
                space_id: None,
            }),
            env: Default::default(),
            extra_mcp: Vec::new(),
            system_instructions: None,
            disable_native_subagents: false,
        };
        self.core
            .doc_host
            .queue_command(chat, SessionCommandPayload::Run { request, message_id: format!("m-{prompt}") })
            .unwrap();
    }

    async fn task(&self, chat: &str, prompt: &str) {
        self.client
            .call(
                methods::MUTATE,
                json!({ "op": "createChat", "chatId": chat, "deviceId": self.core.device_id, "spaceId": "space" }),
            )
            .await
            .unwrap();
        self.core.workspace.rename_chat(chat, "Write the words").unwrap();
        self.send(chat, prompt, true);
    }

    fn archived(&self, chat: &str) -> bool {
        self.core.workspace.chat(chat).unwrap().unwrap().archived
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_is_changed_then_kept_then_gone_on_with() {
    let p = Place::new();
    p.task("t", "one").await;
    wait_for(|| p.replies("t") == 1, "the first turn").await;
    let place = p.cwd("t");
    assert_ne!(place, p.project);
    assert!(!p.project.join("work.txt").exists(), "the project is untouched while the task works");

    p.send("t", "two", false);
    wait_for(|| p.replies("t") == 2, "the change").await;
    assert_eq!(p.cwd("t"), place, "a change goes to the same agent in the same place");
    let work = p.call(methods::TASK_WORK, "t").await.unwrap();
    assert_eq!((&work["isolated"], &work["files"], &work["into"]), (&json!(true), &json!(1), &json!("main")));

    let kept = p.call(methods::KEEP_TASK, "t").await.unwrap();
    assert_eq!(kept, json!({ "status": "kept", "into": "main", "files": 1 }));
    assert_eq!(std::fs::read_to_string(p.project.join("work.txt")).unwrap(), "two");
    assert_eq!(git(&p.project, &["log", "-1", "--format=%s"]), "Write the words");
    assert!(!place.exists());
    assert!(p.archived("t"));

    p.send("t", "three", false);
    wait_for(|| p.replies("t") == 3, "a turn after the work was kept").await;
    assert_eq!(std::fs::read_to_string(place.join("work.txt")).unwrap(), "three");
    assert_eq!(std::fs::read_to_string(p.project.join("work.txt")).unwrap(), "two");
    assert!(!p.archived("t"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_is_told_and_the_task_stays() {
    let p = Place::new();
    p.task("t", "one").await;
    wait_for(|| p.replies("t") == 1, "the turn").await;
    std::fs::write(p.project.join("work.txt"), "mine").unwrap();
    let blocked = p.call(methods::KEEP_TASK, "t").await.unwrap();
    assert_eq!(blocked, json!({ "status": "blocked", "into": "main", "files": ["work.txt"] }));
    git(&p.project, &["add", "."]);
    git(&p.project, &["commit", "-qm", "mine"]);
    let conflict = p.call(methods::KEEP_TASK, "t").await.unwrap();
    assert_eq!(conflict, json!({ "status": "conflict", "into": "main", "files": ["work.txt"] }));
    assert_eq!(std::fs::read_to_string(p.project.join("work.txt")).unwrap(), "mine");
    assert_eq!(std::fs::read_to_string(p.cwd("t").join("work.txt")).unwrap(), "one");
    assert!(!p.archived("t"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_working_task_is_neither_kept_nor_discarded_and_an_ended_one_is_discarded() {
    let p = Place::new();
    p.task("busy", "wait").await;
    wait_for(|| p.core.sessions.turn_in_flight("busy") && p.cwd("busy").join("work.txt").exists(), "the task to work").await;
    for method in [methods::KEEP_TASK, methods::DISCARD_TASK] {
        let said = p.call(method, "busy").await.unwrap_err();
        assert!(said.contains("still working"), "{said}");
    }
    assert!(p.cwd("busy").join("work.txt").exists());

    p.task("t", "one").await;
    wait_for(|| p.replies("t") == 1, "the turn").await;
    p.call(methods::DISCARD_TASK, "t").await.unwrap();
    assert!(!p.cwd("t").exists());
    assert!(!p.project.join("work.txt").exists());
    assert!(p.archived("t"));
    assert_eq!(p.call(methods::TASK_WORK, "t").await.unwrap()["isolated"], json!(false));
}
