//! Helm is a fork of Zeron and must never talk to Zeron's servers.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ZERON: [&str; 4] = ["zeron.sh", "zeron-edge", "client_01KWD0E", "workos.com"];

/// Files that may name those hosts: they never leave the test suite or the
/// design gallery, or belong to the inherited account code no build turns on.
fn exempt(path: &str) -> bool {
    path.contains("/tests/")
        || path.contains("/ui/demos/")
        || path.ends_with("_fixture.luau")
        || path.ends_with("_tests.rs")
        // The fallback address of the inherited account code, unused without an edge.
        || path == "crates/engine/src/auth.rs"
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "node_modules" {
                sources(&path, found);
            }
        } else if path
            .extension()
            .is_some_and(|ext| ["rs", "luau", "json", "toml", "js", "mjs"].iter().any(|e| ext == *e))
        {
            found.push(path);
        }
    }
}

#[test]
fn no_shipped_source_names_a_zeron_server() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files);
    sources(&root.join("apps"), &mut files);
    assert!(files.len() > 500, "only {} sources were read", files.len());
    let mut named = Vec::new();
    for file in files {
        let path = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if exempt(&path) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        // Unit tests sit at the end of their file.
        let shipped = text.split("#[cfg(test)]\nmod ").next().unwrap();
        for (n, line) in shipped.lines().enumerate() {
            if ZERON.iter().any(|host| line.contains(host)) {
                named.push(format!("{path}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(named.is_empty(), "these reach for Zeron's servers:\n{}", named.join("\n"));
}

/// A proxy that refuses every request and remembers the hosts it was asked for.
fn recording_proxy() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut reader = BufReader::new(stream);
                let mut request = String::new();
                if reader.read_line(&mut request).is_err() {
                    return;
                }
                log.lock().unwrap().push(request.split(' ').nth(1).unwrap_or_default().to_string());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let _ = reader
                    .into_inner()
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            });
        }
    });
    (url, asked)
}

fn behind(proxy: &str, bin: &str, data: &Path) -> Command {
    let mut command = Command::new(bin);
    command.env("HELM_ADE_DATA_DIR", data).env("HELM_ADE_DISABLE_NOTIFICATIONS", "1");
    for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        command.env(name, proxy);
    }
    for name in ["NO_PROXY", "no_proxy", "HELM_ADE_RELEASES_URL"] {
        command.env_remove(name);
    }
    command
}

fn assert_no_zeron(asked: &[String]) {
    assert!(
        !asked.iter().any(|host| ZERON.iter().any(|zeron| host.contains(zeron))),
        "a Zeron server was asked: {asked:?}"
    );
}

#[test]
fn checking_for_updates_asks_helm_s_releases_only() {
    let dir = tempfile::tempdir().unwrap();
    let (proxy, asked) = recording_proxy();
    let output = behind(&proxy, env!("CARGO_BIN_EXE_helm-ade"), dir.path())
        .args(["update", "--check"])
        .output()
        .unwrap();
    let asked = asked.lock().unwrap().clone();
    assert!(asked.iter().any(|host| host.contains("github.com")), "{asked:?} {output:?}");
    assert_no_zeron(&asked);
}

#[test]
fn a_starting_engine_is_local_and_asks_no_zeron_server() {
    let dir = tempfile::tempdir().unwrap();
    let (proxy, asked) = recording_proxy();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = behind(&proxy, env!("CARGO_BIN_EXE_helm-ade-engine"), dir.path())
        .env("HELM_ADE_IPC_PORT", port.to_string())
        .spawn()
        .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let info = runtime.block_on(async {
        let deadline = Instant::now() + Duration::from_secs(60);
        let client = loop {
            match zeron_rpc::connect_ipc(port, Some(dir.path())).await {
                Ok(client) => break client,
                Err(err) if Instant::now() >= deadline => return Err(err.to_string()),
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        };
        client
            .call(zeron_rpc::methods::ENGINE_READY, serde_json::json!({}))
            .await
            .map_err(|err| err.to_string())?;
        let info = client
            .call(zeron_rpc::methods::ENGINE_INFO, serde_json::json!({}))
            .await
            .map_err(|err| err.to_string())?;
        // Past the engine's first update check, 20 seconds after it starts.
        tokio::time::sleep(Duration::from_secs(25)).await;
        let _ = client.call(zeron_rpc::methods::STOP_ENGINE, serde_json::json!({})).await;
        Ok(info)
    });
    if info.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let info = info.expect("the engine serves its port");
    assert_eq!(info["workspaceScope"], "local", "{info}");
    let asked = asked.lock().unwrap().clone();
    assert!(!asked.is_empty(), "nothing went through the proxy, so this proves nothing");
    assert_no_zeron(&asked);
}
