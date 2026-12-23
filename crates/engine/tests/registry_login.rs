#![cfg(unix)]

use std::{path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use zeron_engine::{AgentAccounts, AgentAccountsConfig};
use zeron_proto::{AgentLoginStatus, HarnessId, RegistryAgent};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-registry-login.py")
}

fn added() -> RegistryAgent {
    static AGENTS: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = AGENTS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("fake-login")).unwrap();
        let record = serde_json::json!({
            "id": "fake-login", "name": "Fake Login", "version": "1.0.0", "kind": "binary",
            "program": fixture(), "args": [], "env": {}, "verified": true
        });
        std::fs::write(dir.path().join("fake-login/agent.json"), record.to_string()).unwrap();
        unsafe { std::env::set_var("HELM_ADE_AGENTS_DIR", dir.path()) };
        dir
    });
    let _ = dir;
    let agent = RegistryAgent::new("fake-login").unwrap();
    assert!(zeron_harness::acp_registry::installed(agent));
    agent
}

fn has_python() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "pass"])
        .status()
        .is_ok_and(|s| s.success())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_registry_agents_sign_in_finishes_through_the_browser() {
    if !has_python() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let agent = added();
    let accounts = AgentAccounts::new(AgentAccountsConfig::isolated(&dir.path().join("accounts")));
    let start = accounts
        .start_login(HarnessId::Registry(agent))
        .await
        .expect("the sign-in starts");
    let mut page = None;
    for _ in 0..100 {
        let poll = accounts.poll_login(&start.login_id).await.unwrap();
        assert_eq!(poll.status, AgentLoginStatus::Pending, "{poll:?}");
        if let (Some(url), Some(port)) = (poll.url.clone(), poll.callback_port) {
            page = Some((url, port));
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (url, port) = page.expect("the sign-in's page, with its loopback callback");
    assert!(url.starts_with("https://auth.example.com/authorize"), "{url}");
    let mut browser = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    browser
        .write_all(b"GET /callback?code=abc&state=s HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await
        .unwrap();
    let mut reply = String::new();
    tokio::time::timeout(Duration::from_secs(40), browser.read_to_string(&mut reply))
        .await
        .expect("the callback answers in time")
        .unwrap();
    assert!(reply.ends_with("signed in"), "{reply:?}");

    let mut done = false;
    for _ in 0..100 {
        let poll = accounts.poll_login(&start.login_id).await.unwrap();
        match poll.status {
            AgentLoginStatus::Done => {
                done = true;
                break;
            }
            AgentLoginStatus::Error => panic!("sign-in failed: {poll:?}"),
            AgentLoginStatus::Pending => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    assert!(done, "the sign-in finishes");
}
