#![allow(clippy::result_large_err)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;

use zeron_engine::{
    BranchHeadContext, ChangeRequestError, CheckoutChangeRequestLookup, CheckoutChangeRequests,
    CheckoutSourceContext, EngineCore, HarnessRegistry,
};
use zeron_harness::{Harness, HarnessError, RunControls};
use zeron_proto::{
    AgentEvent, ChangeRequestState, ChangeRequestSummary, DoneStatus, HarnessId, Model,
    ReasoningLevel, RunRequest, SteeringMode,
};
use zeron_rpc::methods;

struct InstantHarness(HarnessId);

#[async_trait]
impl Harness for InstantHarness {
    fn id(&self) -> HarnessId {
        self.0
    }
    fn display_name(&self) -> &str {
        "Instant"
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
    fn prewarms(&self) -> bool {
        true
    }
    async fn prewarm(&self, _key: &str, _request: RunRequest) -> Result<(), HarnessError> {
        Ok(())
    }
    async fn run(
        &self,
        _request: RunRequest,
        _controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        Ok(futures::stream::iter([
            Ok(AgentEvent::SessionStarted {
                harness: self.0,
                model: "instant-1".into(),
                tools: vec![],
                cwd: "/tmp".into(),
                session_id: "hs-1".into(),
                assistant_message_id: "a-1".into(),
            }),
            Ok(AgentEvent::TextDelta {
                text: "remote reply".into(),
            }),
            Ok(AgentEvent::Done {
                status: DoneStatus::Completed,
                result: None,
                error: None,
                session_id: Some("hs-1".into()),
            }),
        ])
        .boxed())
    }
}

fn registry() -> Arc<HarnessRegistry> {
    registry_for(HarnessId::Mock)
}

fn registry_for(harness: HarnessId) -> Arc<HarnessRegistry> {
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(InstantHarness(harness)));
    Arc::new(registry)
}

fn assemble(dir: &std::path::Path, device_id: &str) -> EngineCore {
    std::fs::create_dir_all(dir).expect("create data dir");
    std::fs::write(dir.join("device-id"), device_id).expect("write device id");
    EngineCore::assemble(dir, registry(), HarnessId::Mock).expect("engine assembles")
}

struct StaticChangeRequestLookup {
    source: CheckoutSourceContext,
    summary: ChangeRequestSummary,
    resolves: AtomicUsize,
}

#[async_trait]
impl CheckoutChangeRequestLookup for StaticChangeRequestLookup {
    async fn inspect_checkout(
        &self,
        _cwd: &std::path::Path,
    ) -> Result<CheckoutSourceContext, ChangeRequestError> {
        Ok(self.source.clone())
    }

    async fn resolve_github_source(
        &self,
        _source: &CheckoutSourceContext,
    ) -> Result<Option<ChangeRequestSummary>, ChangeRequestError> {
        self.resolves.fetch_add(1, Ordering::AcqRel);
        Ok(Some(self.summary.clone()))
    }
}

fn init_git_repo(path: &std::path::Path) {
    std::fs::create_dir_all(path).expect("create git fixture");
    let status = std::process::Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(path)
        .status()
        .expect("spawn git init");
    assert!(status.success(), "git init failed");
}

fn change_request_lookup(root: &std::path::Path) -> Arc<StaticChangeRequestLookup> {
    Arc::new(StaticChangeRequestLookup {
        source: CheckoutSourceContext {
            checkout_root: root.to_owned(),
            branch: BranchHeadContext::resolve(
                "feature/status",
                Some("origin/feature/status"),
                Some("origin"),
                Some("https://github.com/acme/zeron.git"),
            ),
            default_branch: Some("main".into()),
        },
        summary: ChangeRequestSummary {
            provider: "github".into(),
            number: 90,
            title: "Stream checkout pull request".into(),
            url: "https://github.com/acme/zeron/pull/90".into(),
            state: ChangeRequestState::Open,
            base_ref: "main".into(),
            head_ref: "feature/status".into(),
            signals: None,
        },
        resolves: AtomicUsize::new(0),
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn checkout_change_request_accepts_a_local_chats_source_root() {
    let dirs = tempfile::tempdir().expect("tempdir");
    let checkout = dirs.path().join("checkout");
    init_git_repo(&checkout);
    let app = checkout.join("app");
    std::fs::create_dir_all(&app).expect("app folder");
    let repo_root = std::fs::canonicalize(&checkout).expect("canonical checkout");

    let mut core = assemble(&dirs.path().join("b"), "device-b");
    core.change_requests = CheckoutChangeRequests::new(
        core.repos.clone(),
        "device-b",
        change_request_lookup(&checkout),
    );
    core.workspace
        .create_chat(
            "chat-outside-projects",
            None,
            Some("device-b"),
            None,
            Some(app.to_string_lossy().into_owned()),
        )
        .expect("chat");
    core.workspace
        .set_chat_source_context(
            "chat-outside-projects",
            &zeron_proto::ConversationSourceContext {
                checkout_id: "checkout".into(),
                repo_root: repo_root.to_string_lossy().into_owned(),
                cwd: app.to_string_lossy().into_owned(),
                branch: "feature/status".into(),
                head_sha: None,
                observed_at: chrono::Utc::now(),
            },
        )
        .expect("source context");
    let client = zeron_rpc::memory_client(core.rpc_service());

    let mut watch = client
        .subscribe_checked(
            methods::WATCH_CHECKOUT_CHANGE_REQUEST,
            serde_json::json!({ "cwd": repo_root }),
        )
        .await
        .expect("a local chat's source root is a known checkout");
    tokio::time::timeout(Duration::from_secs(5), watch.recv())
        .await
        .expect("frame before timeout")
        .expect("initial frame");

    std::fs::remove_dir_all(&checkout).expect("remove checkout");
    let rejected = match client
        .subscribe_checked(
            methods::WATCH_CHECKOUT_CHANGE_REQUEST,
            serde_json::json!({ "cwd": repo_root }),
        )
        .await
    {
        Ok(_) => panic!("a removed checkout must be rejected"),
        Err(error) => error,
    };
    assert!(rejected.to_string().contains("not a known checkout"));

    core.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_warm_start_is_answered_and_kept() {
    let dirs = tempfile::tempdir().unwrap();
    let core = assemble(&dirs.path().join("core"), "warm-core");
    let folder = dirs.path().join("project");
    std::fs::create_dir(&folder).unwrap();
    let client = zeron_rpc::memory_client(core.rpc_service());
    let chat = "3f3b2a1c-9d4e-4c5b-8a7f-123456789abc";
    let request = serde_json::json!({ "prompt": "", "harness": "mock", "model": "instant-1", "reasoning": null,
        "cwd": folder.to_string_lossy(), "sandbox": "workspace-write", "resume": null });
    let answer = client
        .call(
            methods::WARM_START,
            serde_json::json!({ "chatId": chat, "typed": false, "request": request }),
        )
        .await
        .expect("warm start answered");
    assert_eq!(answer["outcome"], "started");
    assert_eq!(core.sessions.warm_chats(), vec![chat.to_string()]);
    core.shutdown().await;
}
