use futures::StreamExt;
use std::{path::PathBuf, sync::Arc, time::Duration};
use zeron_engine::{EngineCore, HarnessRegistry};
use zeron_preview::discovery::Listener;
use zeron_proto::HarnessId;
use zeron_rpc::{RpcReply, RpcService, methods};

fn server(cwd: &std::path::Path, port: u16) -> (PathBuf, Listener) {
    (
        cwd.to_path_buf(),
        Listener {
            pid: port as u32,
            parent: 1,
            cwd: cwd.to_path_buf(),
            args: vec!["node".into(), "vite".into()],
            started_at: 1,
            address: ([127, 0, 0, 1], port).into(),
            zeron_owned: true,
            origin: None,
            chat_id: None,
            signing_in: false,
            test_run: false,
        },
    )
}

#[tokio::test]
async fn preview_watch_follows_the_session_checkout() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let (a, b) = (root.join("a"), root.join("b"));
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let core = EngineCore::assemble(
        &root.join("engine"),
        Arc::new(HarnessRegistry::new()),
        HarnessId::Mock,
        None,
    )
    .unwrap();
    core.workspace
        .create_chat("chat", None, Some(&core.device_id), None, Some(a.to_string_lossy().into_owned()))
        .unwrap();
    let catalog = core.previews.catalog();
    catalog
        .replace_local(vec![server(&a, 5173), server(&b, 5174)])
        .unwrap();
    let rpc = core.rpc_service();
    let RpcReply::Stream(mut stream) = rpc
        .handle(methods::WATCH_PREVIEWS, serde_json::json!({ "chatId": "chat" }))
        .await
        .unwrap()
    else {
        panic!("expected preview watch")
    };
    let first = stream.next().await.unwrap();
    assert_eq!(first["services"].as_array().unwrap().len(), 1);
    assert_eq!(first["services"][0]["port"], 5173);
    assert_eq!(first["remote"], false);
    core.workspace
        .set_chat_cwd("chat", &b.to_string_lossy())
        .unwrap();
    let next = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next["services"][0]["port"], 5174);
    catalog.replace_local(Vec::new()).unwrap();
    let next = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next["services"], serde_json::json!([]));
    drop(stream);
    core.shutdown().await;
}
