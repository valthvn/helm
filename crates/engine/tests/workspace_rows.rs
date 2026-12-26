use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;

use zeron_doc::{CommandBasedOn, SessionCommandEntry, SessionCommandPayload, SessionCommandStatus};
use zeron_engine::{EngineCore, HarnessRegistry};
use zeron_harness::{Harness, HarnessError, RunControls};
use zeron_proto::{
    AgentEvent, ChatConfig, DoneStatus, HarnessId, Model, ReasoningLevel, RunRequest,
    SessionStatus, SteeringMode,
};
use zeron_rpc::methods;

const VIEWER: &str = "viewer-device";

struct ScriptedHarness {
    id: HarnessId,
    text: &'static str,
    step_delay: Duration,
}

#[async_trait]
impl Harness for ScriptedHarness {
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
        _request: RunRequest,
        _controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<AgentEvent, HarnessError>>(16);
        let harness = self.id;
        let text = self.text;
        let delay = self.step_delay;
        tokio::spawn(async move {
            let script = vec![
                AgentEvent::SessionStarted {
                    harness,
                    model: "scripted-1".into(),
                    tools: vec![],
                    cwd: "/tmp".into(),
                    session_id: "hs-1".into(),
                    assistant_message_id: "a-1".into(),
                },
                AgentEvent::TextDelta { text: text.into() },
                AgentEvent::Done {
                    status: DoneStatus::Completed,
                    result: None,
                    error: None,
                    session_id: Some("hs-1".into()),
                },
            ];
            for event in script {
                if tx.send(Ok(event)).await.is_err() {
                    return;
                }
                tokio::time::sleep(delay).await;
            }
        });
        Ok(futures::stream::unfold(rx, |mut rx| async move {
            rx.recv().await.map(|event| (event, rx))
        })
        .boxed())
    }
}

fn registry() -> Arc<HarnessRegistry> {
    let registry = HarnessRegistry::new();
    registry.register(Arc::new(ScriptedHarness {
        id: HarnessId::Mock,
        text: "Hello",
        step_delay: Duration::from_millis(60),
    }));
    registry.register(Arc::new(ScriptedHarness {
        id: HarnessId::Cursor,
        text: "From cursor",
        step_delay: Duration::from_millis(10),
    }));
    Arc::new(registry)
}

fn assemble(dir: &std::path::Path, device_id: &str) -> EngineCore {
    std::fs::create_dir_all(dir).expect("create data dir");
    std::fs::write(dir.join("device-id"), device_id).expect("write device id");
    EngineCore::assemble(dir, registry(), HarnessId::Mock).expect("engine core assembles")
}

async fn wait_for<F>(mut predicate: F, what: &str)
where
    F: FnMut() -> bool,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !predicate() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn run_request(prompt: &str) -> RunRequest {
    RunRequest {
        mcp: None,
        prompt: prompt.into(),
        harness: None,
        model: None,
        reasoning: None,
        model_options: Default::default(),
        cwd: "/tmp".into(),
        access: Default::default(),
        plan: false,
        code_mode: false,
        zeron_mcp_only: false,
        attachments: Vec::new(),
        worktree: None,
        resume: None,
        env: Default::default(),
        extra_mcp: Vec::new(),
        system_instructions: None,
        disable_native_subagents: false,
    }
}

fn queue_run(core: &EngineCore, chat_id: &str, command_id: &str, message_id: &str) {
    queue_run_with(
        core,
        chat_id,
        command_id,
        message_id,
        run_request("go do it"),
    );
}

fn queue_run_with(
    core: &EngineCore,
    chat_id: &str,
    command_id: &str,
    message_id: &str,
    request: RunRequest,
) {
    let handle = core.doc_host.open(chat_id).expect("open chat");
    let now = chrono::Utc::now().timestamp_millis();
    handle
        .doc()
        .queue_command(&SessionCommandEntry {
            id: command_id.into(),
            payload: SessionCommandPayload::Run {
                request,
                message_id: message_id.into(),
            },
            issued_by: VIEWER.into(),
            issued_at: now,
            based_on: None::<CommandBasedOn>,
            expires_at: None,
            status: SessionCommandStatus::Pending,
            resolution: None,
        })
        .expect("queue command");
}

#[tokio::test]
async fn the_workspace_rows_follow_what_the_interface_asks() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");
    let client = zeron_rpc::memory_client(core.rpc_service());
    let mutate = |params: serde_json::Value| client.call(methods::MUTATE, params);

    mutate(serde_json::json!({
        "op": "createSpace", "spaceId": "space-1", "deviceId": "dev-a", "path": "/tmp"
    }))
    .await
    .expect("create space");
    mutate(serde_json::json!({ "op": "createChat", "chatId": "chat-1", "spaceId": "space-1" }))
        .await
        .expect("create chat");
    let space = || {
        let spaces = core.workspace.read_spaces().unwrap();
        spaces.into_iter().find(|s| s.id == "space-1").expect("the space's row")
    };
    let chat = || core.workspace.chat("chat-1").unwrap().expect("the chat's row");
    assert_eq!((space().device_id.as_str(), space().path.as_str()), ("dev-a", "/tmp"));
    assert_eq!(chat().space_id.as_deref(), Some("space-1"));

    queue_run(&core, "chat-1", "cmd-run-1", "m-1");
    wait_for(|| chat().last_message_preview.as_deref() == Some("Hello"), "assistant preview").await;
    wait_for(
        || {
            let sessions = core.workspace.read_sessions().unwrap_or_default();
            sessions.iter().any(|s| {
                s.chat_id == "chat-1" && s.device_id == "dev-a" && s.status == SessionStatus::Idle
            })
        },
        "the run's session row to settle",
    )
    .await;

    mutate(serde_json::json!({ "op": "renameChat", "chatId": "chat-1", "title": "Renamed" }))
        .await
        .expect("rename chat");
    mutate(serde_json::json!({ "op": "setChatArchived", "chatId": "chat-1", "archived": true }))
        .await
        .expect("archive chat");
    assert_eq!(chat().title.as_deref(), Some("Renamed"));
    assert!(chat().archived);

    mutate(serde_json::json!({
        "op": "setSpaceIcon", "spaceId": "space-1", "icon": { "emoji": "🚀", "hue": "amber" }
    }))
    .await
    .expect("set space icon");
    let icon = space().icon.expect("the icon");
    assert_eq!((icon.emoji.as_deref(), icon.hue.as_deref()), (Some("🚀"), Some("amber")));
    assert!(
        mutate(serde_json::json!({
            "op": "setSpaceIcon", "spaceId": "space-1", "icon": { "image": "file:///etc/passwd" }
        }))
        .await
        .is_err()
    );
    assert_eq!(space().icon.and_then(|i| i.emoji).as_deref(), Some("🚀"));

    mutate(serde_json::json!({ "op": "setSpaceAccess", "spaceId": "space-1", "access": "supervised" }))
        .await
        .expect("set a project's level");
    assert_eq!(space().access, Some(zeron_proto::AccessMode::Supervised));
    for bad in [
        serde_json::json!({ "op": "setSpaceAccess", "spaceId": "space-1", "access": "everything" }),
        serde_json::json!({ "op": "setSpaceAccess", "spaceId": "nope", "access": "supervised" }),
    ] {
        assert!(mutate(bad).await.is_err());
    }
    assert_eq!(space().access, Some(zeron_proto::AccessMode::Supervised));

    mutate(serde_json::json!({ "op": "renameDevice", "deviceId": "dev-a", "name": "My laptop" }))
        .await
        .expect("rename device");
    let devices = core.workspace.read_devices().unwrap();
    assert!(devices.iter().any(|d| d.id == "dev-a" && d.name == "My laptop"));

    core.shutdown().await;
}

#[tokio::test]
async fn claim_on_first_command_creates_the_chat_row() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");

    queue_run(&core, "chat-claimed", "cmd-claim-1", "m-1");
    wait_for(
        || {
            core.workspace
                .chat("chat-claimed")
                .ok()
                .flatten()
                .is_some_and(|c| c.device_id == "dev-a" && c.cwd.as_deref() == Some("/tmp"))
        },
        "claimed chat row",
    )
    .await;

    core.shutdown().await;
}

#[tokio::test]
async fn a_projectless_claim_makes_no_space_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");
    let mut request = run_request("projectless");
    request.cwd = "~".into();
    core.doc_host
        .queue_command(
            "projectless",
            SessionCommandPayload::Run {
                request,
                message_id: "projectless-msg".into(),
            },
        )
        .unwrap();
    wait_for(|| core.workspace.chat("projectless").unwrap().is_some(), "the claim").await;
    let check = |core: &EngineCore| {
        let row = core.workspace.chat("projectless").unwrap().unwrap();
        assert_eq!(row.device_id, "dev-a");
        assert_eq!(row.space_id, None);
        assert!(zeron_proto::projectless::is_scratch_cwd(row.cwd.as_deref().unwrap()));
        assert_eq!(core.workspace.read_chats().unwrap().len(), 1);
        assert!(core.workspace.read_spaces().unwrap().is_empty());
    };
    check(&core);
    core.shutdown().await;
    drop(core);

    let core = assemble(dir.path(), "dev-a");
    check(&core);
    core.shutdown().await;
}

#[tokio::test]
async fn claim_resolves_a_worktree_cwd_to_the_repo_root_space() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");
    let client = zeron_rpc::memory_client(core.rpc_service());

    let repo = tempfile::tempdir().unwrap();
    let root = repo.path().join("proj");
    let wt = repo.path().join("clever-ember");
    std::fs::create_dir_all(root.join(".git/worktrees/clever-ember")).unwrap();
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(
        wt.join(".git"),
        format!(
            "gitdir: {}\n",
            root.join(".git/worktrees/clever-ember").display()
        ),
    )
    .unwrap();

    client
        .call(
            methods::MUTATE,
            serde_json::json!({
                "op": "createSpace", "spaceId": "space-proj", "deviceId": "dev-a",
                "path": root.to_string_lossy(),
            }),
        )
        .await
        .expect("create space");

    let request = RunRequest {
        cwd: wt.to_string_lossy().into_owned(),
        ..run_request("go do it")
    };
    queue_run_with(&core, "chat-wt", "cmd-wt-1", "m-1", request);
    wait_for(
        || {
            core.workspace
                .chat("chat-wt")
                .ok()
                .flatten()
                .is_some_and(|c| c.space_id.as_deref() == Some("space-proj"))
        },
        "worktree chat attributed to the project space",
    )
    .await;
    let spaces = core.workspace.read_spaces().unwrap_or_default();
    assert_eq!(
        spaces.len(),
        1,
        "no phantom space for the worktree: {spaces:?}"
    );
    core.shutdown().await;
}

#[tokio::test]
async fn claimed_chat_row_records_the_run_harness() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");

    let request = RunRequest {
        harness: Some(HarnessId::Cursor),
        ..run_request("go do it")
    };
    queue_run_with(&core, "chat-glyph", "cmd-glyph-1", "m-1", request);
    wait_for(
        || {
            core.workspace
                .chat("chat-glyph")
                .ok()
                .flatten()
                .and_then(|c| c.config)
                .is_some_and(|c| c.harness == HarnessId::Cursor)
        },
        "claimed row carries the dispatched harness",
    )
    .await;
    core.shutdown().await;
}

#[tokio::test]
async fn non_host_engine_leaves_remote_chats_commands_alone() {
    let dir_a = tempfile::tempdir().unwrap();
    let a = assemble(dir_a.path(), "dev-a");

    a.workspace
        .create_space("space-remote", "dev-b", "/tmp/remote", None, false)
        .expect("create remote space row");
    a.workspace
        .create_chat("chat-remote", Some("space-remote"), None, None, None)
        .expect("create remote-hosted chat row");
    queue_run(&a, "chat-remote", "cmd-remote-1", "m-1");

    tokio::time::sleep(Duration::from_millis(400)).await;
    let handle = a.doc_host.open("chat-remote").expect("open chat");
    let commands = handle.doc().read_commands().expect("read commands");
    assert_eq!(commands.len(), 1);
    assert_eq!(
        commands[0].status,
        SessionCommandStatus::Pending,
        "command must stay pending"
    );
    let entries = handle.doc().read_entries().expect("read entries");
    assert!(
        entries.is_empty(),
        "non-host must not write entries: {entries:#?}"
    );
    assert!(a.sessions.session_status("chat-remote").is_none());

    a.shutdown().await;
}

#[tokio::test]
async fn chat_config_selects_the_run_harness() {
    let dir_a = tempfile::tempdir().unwrap();
    let a = assemble(dir_a.path(), "dev-a");

    a.workspace
        .create_space("space-cfg", "dev-a", "/tmp/cfg", None, false)
        .expect("create space");
    a.workspace
        .create_chat(
            "chat-cfg",
            Some("space-cfg"),
            None,
            Some(ChatConfig {
                harness: HarnessId::Cursor,
                model: None,
                reasoning: None,
                unrecognized_reasoning: None,
                model_options: Default::default(),
                access: Default::default(),
                plan: false,
            }),
            None,
        )
        .expect("create configured chat");
    queue_run(&a, "chat-cfg", "cmd-cfg-1", "m-1");

    let handle = a.doc_host.open("chat-cfg").expect("open chat");
    wait_for(
        || {
            handle.doc().read_entries().unwrap_or_default().iter().any(|e| {
                e.parts.iter().any(
                    |p| matches!(p, zeron_doc::MessagePart::Text { text, .. } if text == "From cursor"),
                )
            })
        },
        "configured-harness output",
    )
    .await;

    a.shutdown().await;
}

#[tokio::test]
async fn legacy_workspace_doc_migrates_instantly_on_first_boot() {
    use zeron_proto::{Chat, Device, Session, Space};

    let dir_a = tempfile::tempdir().unwrap();
    let org_dir = dir_a.path().join("orgs").join("dev-org").join("dev-user");
    {
        let store = zeron_store::DocsStore::open(&org_dir).expect("open store");
        let legacy = zeron_doc::WorkspaceDoc::new();
        let now = chrono::Utc::now();
        legacy
            .upsert_device(&Device {
                id: "dev-a".into(),
                name: "old laptop".into(),
                platform: "linux".into(),
                last_seen_at: Some(now),
                created_at: Some(now),
                version: Some("0.1.17".into()),
                cursor_sdk_version: None,
                capabilities: Vec::new(),
            })
            .unwrap();
        legacy
            .upsert_space(&Space {
                id: "space-legacy".into(),
                device_id: "dev-a".into(),
                path: "/tmp/legacy".into(),
                name: Some("Legacy Space".into()),
                git_detected: true,
                git_checked_at: Some(now),
                checkout_id: Some("co-1".into()),
                repository_id: None,
                github_repo: None,
                icon: None,
                access: None,
                created_at: now,
            })
            .unwrap();
        legacy
            .upsert_chat(&Chat {
                id: "chat-legacy".into(),
                device_id: "dev-a".into(),
                title: Some("Migrated chat".into()),
                archived: false,
                cwd: Some("/tmp/legacy".into()),
                branch: Some("main".into()),
                checkout_id: None,
                source_context: None,
                config: None,
                last_message_preview: Some("old preview".into()),
                last_message_at: Some(now),
                created_at: now,
                harness_session_id: Some("hs-9".into()),
                room_gen: None,
                parent_chat_id: None,
                child_kind: None,
                harness_session_cwd: Some("/tmp/legacy".into()),
                harness_session_harness: None,
                space_id: Some("space-legacy".into()),
                last_seen_at: Some(now),
                sleep: None,
            })
            .unwrap();
        legacy
            .upsert_session(&Session {
                last_completed_turn: None,
                last_turn_outcome: None,
                terminal_activity: None,
                running_subagents: 0,
                background_tasks: Vec::new(),
                chat_id: "chat-legacy".into(),
                device_id: "dev-a".into(),
                status: SessionStatus::Idle,
                started_at: Some(now),
                updated_at: now,
                waiting: None,
                blocked_on_wait: false,
            })
            .unwrap();
        store
            .save_snapshot("workspace2", &legacy.export_snapshot().unwrap())
            .expect("save legacy snapshot");
    }

    let a = assemble(dir_a.path(), "dev-a");
    let chats = a.workspace.read_chats().expect("chats");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].title.as_deref(), Some("Migrated chat"));
    assert_eq!(chats[0].harness_session_id.as_deref(), Some("hs-9"));
    assert_eq!(chats[0].space_id.as_deref(), Some("space-legacy"));
    let spaces = a.workspace.read_spaces().expect("spaces");
    assert_eq!(spaces.len(), 1);
    assert!(spaces[0].git_detected);
    let devices = a.workspace.read_devices().expect("devices");
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "old laptop");

    a.shutdown().await;

    let store = zeron_store::DocsStore::open(&org_dir).expect("reopen store");
    assert!(
        store
            .load_snapshot(zeron_doc::REGISTRY_DOC_ID)
            .expect("load registry snapshot")
            .is_some(),
        "registry snapshot persisted"
    );
    assert!(
        store
            .load_snapshot("workspace2")
            .expect("load legacy snapshot")
            .is_some(),
        "legacy snapshot retained for rollback"
    );
}

fn git(cwd: &std::path::Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@test")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@test")
        .output()
        .expect("git spawns");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
}

fn project_look(core: &EngineCore, id: &str) -> Option<(String, Option<String>)> {
    let space = core.workspace.read_spaces().ok()?.into_iter().find(|s| s.id == id)?;
    Some((space.display_name().to_owned(), space.icon.and_then(|icon| icon.emoji)))
}

#[tokio::test]
async fn a_repositorys_name_and_icon_are_the_same_on_every_copy() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");

    let folders = tempfile::tempdir().unwrap();
    let folder = |name: &str| folders.path().join(name);
    std::fs::create_dir_all(folder("flint")).unwrap();
    git(&folder("flint"), &["init", "-q", "-b", "main"]);
    git(&folder("flint"), &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(folders.path(), &["clone", "-q", "flint", "flint-work"]);
    git(folders.path(), &["clone", "-q", "flint", "flint-three"]);
    for name in ["scratch", "scratch-b/scratch"] {
        std::fs::create_dir_all(folder(name)).unwrap();
        git(&folder(name), &["init", "-q", "-b", "main"]);
    }

    let path = |name: &str| folder(name).to_str().unwrap().to_owned();
    for (id, name) in
        [("copy-a", "flint"), ("copy-b", "flint-work"), ("scratch-a", "scratch"), ("scratch-b", "scratch-b/scratch")]
    {
        core.workspace.create_space(id, "dev-a", &path(name), None, true).unwrap();
    }
    let identity = |id: &str| {
        let spaces = core.workspace.read_spaces().unwrap_or_default();
        spaces.into_iter().find(|s| s.id == id).and_then(|s| s.repository_id)
    };
    wait_for(
        || {
            identity("copy-a").is_some_and(|i| i.starts_with("commit:"))
                && identity("copy-b") == identity("copy-a")
                && identity("scratch-a").is_some_and(|i| i.starts_with("local:"))
                && identity("scratch-b").is_some_and(|i| i.starts_with("local:"))
        },
        "the engine to stamp the copies",
    )
    .await;

    let client = zeron_rpc::memory_client(core.rpc_service());
    for change in [
        serde_json::json!({ "op": "renameSpace", "spaceId": "copy-a", "name": "Flint" }),
        serde_json::json!({ "op": "setSpaceIcon", "spaceId": "copy-b", "icon": { "emoji": "🚀" } }),
        serde_json::json!({ "op": "renameSpace", "spaceId": "scratch-a", "name": "Mine" }),
    ] {
        client.call(methods::MUTATE, change).await.expect("change the project");
    }

    let shared = Some(("Flint".to_owned(), Some("🚀".to_owned())));
    wait_for(
        || project_look(&core, "copy-a") == shared && project_look(&core, "copy-b") == shared,
        "the same look on both copies",
    )
    .await;
    assert_eq!(project_look(&core, "scratch-a").map(|l| l.0).as_deref(), Some("Mine"));
    assert_eq!(project_look(&core, "scratch-b"), Some(("scratch".to_owned(), None)));

    core.workspace.create_space("copy-c", "dev-a", &path("flint-three"), None, true).unwrap();
    wait_for(|| project_look(&core, "copy-c") == shared, "the look on the newcomer").await;
    assert_eq!(project_look(&core, "copy-a"), shared, "its arrival changes nobody");

    core.shutdown().await;
}

#[tokio::test]
async fn remove_device_retires_an_old_device_and_refuses_this_one() {
    let dir = tempfile::tempdir().unwrap();
    let core = assemble(dir.path(), "dev-a");
    core.workspace.upsert_device_row(&zeron_proto::Device {
        id: "dev-old".into(),
        name: "old computer".into(),
        platform: "linux".into(),
        last_seen_at: None,
        created_at: None,
        version: None,
        cursor_sdk_version: None,
        capabilities: Vec::new(),
    });
    let client = zeron_rpc::memory_client(core.rpc_service());
    client
        .call(
            methods::MUTATE,
            serde_json::json!({ "op": "createChat", "chatId": "old-chat", "deviceId": "dev-old" }),
        )
        .await
        .expect("a chat hosted on the old computer");

    let remove = |id: &str| {
        let client = &client;
        let params = serde_json::json!({ "op": "removeDevice", "deviceId": id });
        async move { client.call(methods::MUTATE, params).await.map_err(|e| e.to_string()) }
    };
    let ids = || -> Vec<String> {
        core.workspace.read_devices().unwrap().into_iter().map(|d| d.id).collect()
    };
    assert!(remove("dev-a").await.unwrap_err().contains("this_device"));
    assert!(ids().contains(&"dev-a".to_string()));

    remove("dev-old").await.expect("remove the old computer");
    assert_eq!(ids(), ["dev-a"]);
    assert!(core.workspace.chat("old-chat").unwrap().is_some());
    remove("dev-old").await.expect("removing it again is a no-op");

    core.shutdown().await;
}
