//! Starts an installed Helm on a machine that has never run it and has the fake agent finish a task.
//!
//! `package_smoke <helm-ade> <headless|window> [command to run while it is still open…]`

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use zeron_rpc::{RpcClient, connect_ipc, methods};

const STARTS_WITHIN: Duration = Duration::from_secs(120);
const FINISHES_WITHIN: Duration = Duration::from_secs(90);
/// The last words of the fake agent's script, `default_registry` in `crates/engine/src/registry.rs`.
const LAST_WORDS: &str = "Mock harness reporting in.";

type Outcome<T = ()> = Result<T, String>;

async fn connect(port: u16, data_dir: &Path, app: &mut Child) -> Outcome<RpcClient> {
    let deadline = Instant::now() + STARTS_WITHIN;
    loop {
        if let Some(status) = app.try_wait().map_err(|err| err.to_string())? {
            return Err(format!("Helm closed on its own: {status}"));
        }
        match connect_ipc(port, Some(data_dir)).await {
            Ok(client) => return Ok(client),
            Err(err) if Instant::now() >= deadline => return Err(format!("the engine never answered: {err}")),
            Err(_) => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}

async fn call(client: &RpcClient, method: &str, params: serde_json::Value) -> Outcome<serde_json::Value> {
    client.call(method, params).await.map_err(|err| format!("{method}: {err}"))
}

async fn complete_a_task(client: &RpcClient, project: &Path) -> Outcome {
    let id = || uuid::Uuid::new_v4().to_string();
    let (space, chat) = (id(), id());
    let device = call(client, methods::LOCAL_DEVICE, serde_json::json!({})).await?["deviceId"].clone();
    call(
        client,
        methods::MUTATE,
        serde_json::json!({ "op": "createSpace", "spaceId": space, "deviceId": device, "path": project }),
    )
    .await?;
    call(
        client,
        methods::MUTATE,
        serde_json::json!({
            "op": "createChat",
            "chatId": chat,
            "spaceId": space,
            "config": { "harness": "mock", "model": null, "reasoning": null, "sandbox": "workspace-write" },
        }),
    )
    .await?;
    call(
        client,
        methods::QUEUE_COMMAND,
        serde_json::json!({
            "chatId": chat,
            "command": {
                "kind": "run",
                "messageId": id(),
                "request": {
                    "prompt": "Say hello",
                    "model": null,
                    "reasoning": null,
                    "cwd": project,
                    "sandbox": "workspace-write",
                    "access": "full-access",
                    "resume": null,
                },
            },
        }),
    )
    .await?;
    let mut updates = client
        .subscribe(methods::WATCH_DOC_MESSAGES, serde_json::json!({ "chatId": chat }))
        .await
        .map_err(|err| format!("following the task: {err}"))?;
    let mut transcript = Vec::new();
    let finished = async {
        while let Some(update) = updates.recv().await {
            let frame: zeron_doc::TranscriptFrame = serde_json::from_value(update).map_err(|err| err.to_string())?;
            zeron_doc::apply_transcript_frame(&mut transcript, frame).map_err(|err| err.to_string())?;
            let reply = transcript.iter().find(|entry: &&zeron_doc::SessionMessageEntry| {
                entry.role == zeron_doc::MessageRole::Assistant
                    && entry.status == Some(zeron_doc::MessageStatus::Complete)
            });
            if let Some(reply) = reply {
                let reply = serde_json::to_string(reply).map_err(|err| err.to_string())?;
                return if reply.contains(LAST_WORDS) { Ok(()) } else { Err(format!("unexpected reply: {reply}")) };
            }
        }
        Err("the engine stopped following the task".to_owned())
    };
    tokio::time::timeout(FINISHES_WITHIN, finished)
        .await
        .map_err(|_| "the fake agent never finished".to_owned())?
}

async fn exercise(app: &mut Child, port: u16, root: &Path, while_open: &[String]) -> Outcome {
    let project = root.join("project");
    std::fs::create_dir_all(&project).map_err(|err| err.to_string())?;
    let client = connect(port, &root.join("data"), app).await?;
    println!("PASS: the engine answers");
    complete_a_task(&client, &project).await?;
    println!("PASS: the fake agent finished a task");
    if let Some((program, args)) = while_open.split_first() {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let status = Command::new(program).args(args).status().map_err(|err| format!("{program}: {err}"))?;
        if !status.success() {
            return Err(format!("{program}: {status}"));
        }
    }
    if let Some(status) = app.try_wait().map_err(|err| err.to_string())? {
        return Err(format!("Helm closed on its own: {status}"));
    }
    println!("PASS: Helm is still running");
    // The answer may be lost with the engine.
    let _ = client.call(methods::STOP_ENGINE, serde_json::json!({})).await;
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [exe, mode, while_open @ ..] = args.as_slice() else {
        eprintln!("usage: package_smoke <helm-ade> <headless|window> [command…]");
        std::process::exit(2);
    };
    let root = tempfile::tempdir().expect("a scratch folder");
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr()).expect("a port").port();
    let mut command = Command::new(exe);
    if mode == "headless" {
        command.arg("headless");
    }
    let mut app = command
        .env("HELM_ADE_DATA_DIR", root.path().join("data"))
        .env("HELM_ADE_IPC_PORT", port.to_string())
        .env("HELM_ADE_AUTO_UPDATE", "0")
        .stdin(Stdio::null())
        .spawn()
        .unwrap_or_else(|err| panic!("couldn't start {exe}: {err}"));
    let outcome = exercise(&mut app, port, root.path(), while_open).await;
    let _ = app.kill();
    let _ = app.wait();
    if let Err(message) = outcome {
        let logs = root.path().join("data").join("logs");
        for log in std::fs::read_dir(&logs).into_iter().flatten().flatten() {
            let text = std::fs::read_to_string(log.path()).unwrap_or_default();
            let tail = text.lines().rev().take(60).collect::<Vec<_>>();
            eprintln!("--- {}", log.path().display());
            tail.iter().rev().for_each(|line| eprintln!("{line}"));
        }
        eprintln!("FAIL: {message}");
        std::process::exit(1);
    }
}
