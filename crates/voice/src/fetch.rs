//! One file of a model, fetched so that an interruption loses nothing: what came stays beside it, and the rest is asked for.

use std::{
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use anyhow::{Result, bail};
use reqwest::{StatusCode, header};
use sha2::{Digest, Sha256};

use crate::Artifact;

const SILENCE: Duration = Duration::from_secs(30);
/// Tries in a row that bring nothing before giving up.
const TRIES: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 1000 });

enum Broken {
    /// The network's doing: worth another try.
    Off(anyhow::Error),
    For(anyhow::Error),
}
impl<E: Into<anyhow::Error>> From<E> for Broken {
    fn from(error: E) -> Self {
        Self::For(error.into())
    }
}

async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

/// `progress` hears how much of the file is there, what an earlier try left included.
pub(crate) async fn file(
    client: &reqwest::Client,
    url: &str,
    file: &Artifact,
    dir: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let part = dir.join(format!("{}.part", file.name));
    let (mut tries, mut had) = (0, 0);
    loop {
        let got = tokio::select! {
            // Cancelled already: nothing is begun.
            biased;
            _ = cancelled(cancel) => bail!("Download cancelled"),
            got = attempt(client, url, file, &part, &mut progress) => got,
        };
        match got {
            Ok(()) => break,
            Err(Broken::For(error)) => return Err(error),
            Err(Broken::Off(error)) => {
                let have = std::fs::metadata(&part).map_or(0, |m| m.len());
                tries = if have > had { 1 } else { tries + 1 };
                had = have;
                if tries >= TRIES {
                    return Err(error);
                }
                tokio::select! {
                    biased;
                    _ = cancelled(cancel) => bail!("Download cancelled"),
                    _ = tokio::time::sleep(FIRST_WAIT * 2u32.pow(tries - 1)) => {}
                }
            }
        }
    }
    std::fs::rename(&part, dir.join(&file.name))?;
    Ok(())
}

async fn attempt(
    client: &reqwest::Client,
    url: &str,
    file: &Artifact,
    part: &Path,
    progress: &mut impl FnMut(u64),
) -> Result<(), Broken> {
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(part)?;
    let mut have = out.metadata()?.len();
    if have > file.size {
        out.set_len(0)?;
        have = 0;
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut out, &mut hash)?;
    progress(have);
    if have < file.size {
        let mut request = client.get(url);
        if have > 0 {
            request = request.header(header::RANGE, format!("bytes={have}-"));
        }
        let mut response = tokio::time::timeout(SILENCE, request.send())
            .await
            .map_err(|e| Broken::Off(e.into()))?
            .map_err(|e| Broken::Off(e.into()))?;
        let status = response.status();
        if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
            return Err(Broken::Off(response.error_for_status().unwrap_err().into()));
        }
        response = response.error_for_status()?;
        let resumed = response.status() == StatusCode::PARTIAL_CONTENT
            && response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|range| range.to_str().ok())
                .is_some_and(|range| range.starts_with(&format!("bytes {have}-")));
        if have > 0 && !resumed {
            out.set_len(0)?;
            out.seek(SeekFrom::Start(0))?;
            (have, hash) = (0, Sha256::new());
        }
        loop {
            let chunk = tokio::time::timeout(SILENCE, response.chunk())
                .await
                .map_err(|e| Broken::Off(e.into()))?
                .map_err(|e| Broken::Off(e.into()))?;
            let Some(chunk) = chunk else { break };
            have += chunk.len() as u64;
            if have > file.size {
                break;
            }
            hash.update(&chunk);
            out.write_all(&chunk)?;
            progress(have);
        }
        if have < file.size {
            return Err(Broken::Off(anyhow::anyhow!("The download stopped short")));
        }
    }
    if have != file.size || format!("{:x}", hash.finalize()) != file.sha256 {
        drop(out);
        let _ = std::fs::remove_file(part);
        return Err(Broken::For(anyhow::anyhow!(
            "Model checksum verification failed"
        )));
    }
    out.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::{Shutdown, TcpListener};
    use std::sync::{Arc, Mutex};

    /// Serves `body`, each connection cut after as many bytes as `cuts` says, the last ones whole. Gives the ranges asked.
    fn serve(body: Vec<u8>, cuts: Vec<usize>, ranges: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let told = asked.clone();
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let mut range = String::new();
                for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("range: ") {
                        range = value.to_owned();
                    }
                }
                told.lock().unwrap().push(range.clone());
                let from: usize = range
                    .strip_prefix("bytes=")
                    .and_then(|r| r.strip_suffix('-'))
                    .filter(|_| ranges)
                    .map_or(0, |r| r.parse().unwrap());
                let rest = &body[from..];
                let head = if from > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\n",
                        body.len() - 1,
                        body.len()
                    )
                } else {
                    "HTTP/1.1 200 OK\r\n".into()
                };
                let _ = write!(
                    stream,
                    "{head}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    rest.len()
                );
                let _ = stream
                    .write_all(&rest[..cuts.get(n).map_or(rest.len(), |c| *c.min(&rest.len()))]);
                let _ = stream.flush();
                let _ = stream.shutdown(Shutdown::Write);
            }
        });
        (url, asked)
    }

    fn body() -> Vec<u8> {
        (0..200_000u32).map(|n| (n % 251) as u8).collect()
    }
    fn artifact(body: &[u8]) -> Artifact {
        serde_json::from_value(serde_json::json!({
            "name": "model", "size": body.len(), "sha256": format!("{:x}", Sha256::digest(body)),
        }))
        .unwrap()
    }
    fn get(url: &str, wanted: &Artifact, dir: &Path, progress: impl FnMut(u64)) -> Result<()> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(file(
                &reqwest::Client::new(),
                url,
                wanted,
                dir,
                &AtomicBool::new(false),
                progress,
            ))
    }

    #[test]
    fn a_cut_download_goes_on_from_where_it_was() {
        let (dir, body) = (tempfile::tempdir().unwrap(), body());
        let (url, asked) = serve(body.clone(), vec![70_000, 50_000], true);
        let mut last = 0;
        get(&url, &artifact(&body), dir.path(), |n| {
            assert!(n >= last, "{n} after {last}");
            last = n;
        })
        .unwrap();
        assert_eq!(last, 200_000);
        assert_eq!(std::fs::read(dir.path().join("model")).unwrap(), body);
        assert_eq!(
            *asked.lock().unwrap(),
            ["", "bytes=70000-", "bytes=120000-"]
        );
        assert!(!dir.path().join("model.part").exists());
    }

    #[test]
    fn what_an_earlier_launch_left_is_kept() {
        let (dir, body) = (tempfile::tempdir().unwrap(), body());
        std::fs::write(dir.path().join("model.part"), &body[..150_000]).unwrap();
        let (url, asked) = serve(body.clone(), vec![], true);
        let mut first = None;
        get(&url, &artifact(&body), dir.path(), |n| {
            first.get_or_insert(n);
        })
        .unwrap();
        assert_eq!(first, Some(150_000));
        assert_eq!(std::fs::read(dir.path().join("model")).unwrap(), body);
        assert_eq!(*asked.lock().unwrap(), ["bytes=150000-"]);
    }

    #[test]
    fn a_server_that_cant_resume_starts_over() {
        let (dir, body) = (tempfile::tempdir().unwrap(), body());
        std::fs::write(dir.path().join("model.part"), &body[..150_000]).unwrap();
        let (url, _) = serve(body.clone(), vec![], false);
        get(&url, &artifact(&body), dir.path(), |_| {}).unwrap();
        assert_eq!(std::fs::read(dir.path().join("model")).unwrap(), body);
    }

    #[test]
    fn giving_up_keeps_what_came_and_a_wrong_file_is_thrown_away() {
        let (dir, body) = (tempfile::tempdir().unwrap(), body());
        let (url, asked) = serve(body.clone(), vec![90_000, 0, 0, 0, 0, 0, 0], true);
        assert!(get(&url, &artifact(&body), dir.path(), |_| {}).is_err());
        assert_eq!(asked.lock().unwrap().len(), TRIES as usize);
        assert_eq!(
            std::fs::metadata(dir.path().join("model.part"))
                .unwrap()
                .len(),
            90_000
        );

        let mut wrong = artifact(&body);
        wrong.sha256 = "0".repeat(64);
        let (url, _) = serve(body, vec![], true);
        assert!(get(&url, &wrong, dir.path(), |_| {}).is_err());
        assert!(!dir.path().join("model.part").exists());
        assert!(!dir.path().join("model").exists());
    }
}
