//! What is put before the person in the right panel: what Nemo shows them, and the preview of a task that has finished.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::sync::watch;
use zeron_preview::catalog::Catalog;
use zeron_proto::nemo::{Shown, Showing, is_lead_chat};
use zeron_proto::{Chat, DoneStatus, PreviewService, Session, SessionStatus};

use crate::EngineError;
use crate::nemo::Nemo;
use crate::workspace_host::WeakWorkspaceHost;

/// How long after its turn a task's server may take to answer and be found.
const PREVIEW_COMES: Duration = Duration::from_secs(20);

fn refuse(why: impl Into<String>) -> EngineError {
    EngineError::Other(why.into())
}

/// Whether `service` is a preview of the chat `id`, which works in `cwd` on `device`.
pub(crate) fn is_preview_of(service: &PreviewService, id: &str, device: &str, cwd: Option<&Path>) -> bool {
    service.device_id == device
        && service.zeron_owned
        && (service.chat_id.as_deref() == Some(id) || cwd.is_some_and(|cwd| cwd == Path::new(&service.project_cwd)))
}

/// The address of the task's preview: of the server it started itself, else of one in the same folder. The latest.
fn preview_url(catalog: &Catalog, task: &Chat) -> Option<String> {
    let cwd = task.cwd.as_ref().map(|cwd| Path::new(cwd).canonicalize().unwrap_or_else(|_| cwd.into()));
    let snapshot = catalog.snapshot();
    snapshot
        .services
        .iter()
        .filter(|s| is_preview_of(s, &task.id, &task.device_id, cwd.as_deref()))
        .max_by_key(|s| (s.chat_id.as_deref() == Some(task.id.as_str()), s.started_at))
        .map(|s| format!("{}/", s.url(snapshot.proxy_port)))
}

fn of_task(what: Showing, task: &Chat, nemo: &Nemo) -> Shown {
    Shown {
        what,
        task: Some(task.id.clone()),
        title: task.title.clone().unwrap_or_default(),
        url: None,
        path: None,
        line: None,
        by_nemo: nemo.started(&task.id),
        finished: false,
    }
}

pub(crate) fn preview(catalog: &Catalog, task: &Chat, nemo: &Nemo) -> Result<Shown, EngineError> {
    let url = preview_url(catalog, task).ok_or_else(|| {
        refuse("this task has no preview: nothing it started is serving a page. Its agent can start one if you ask it to")
    })?;
    Ok(Shown { url: Some(url), ..of_task(Showing::Preview, task, nemo) })
}

pub(crate) fn changes(task: &Chat, nemo: &Nemo) -> Shown {
    of_task(Showing::Changes, task, nemo)
}

pub(crate) fn file(task: &Chat, nemo: &Nemo, path: &str, line: Option<u32>) -> Result<Shown, EngineError> {
    let root = task.cwd.as_deref().ok_or_else(|| refuse("this task has no folder"))?;
    let root = Path::new(root).canonicalize().map_err(|_| refuse("this task's folder isn't there any more"))?;
    let found = root.join(path).canonicalize().ok().filter(|found| found.is_file());
    let inside = found.as_deref().and_then(|found| found.strip_prefix(&root).ok());
    let inside = inside.ok_or_else(|| refuse("there is no such file in this task's folder"))?;
    let path = inside.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
    Ok(Shown { path: Some(path), line: line.filter(|line| *line > 0), ..of_task(Showing::File, task, nemo) })
}

pub(crate) fn page(previews: &zeron_preview::PreviewService, title: &str, html: String) -> Result<Shown, EngineError> {
    let snapshot = previews.catalog().snapshot();
    if let Some(error) = snapshot.error {
        return Err(refuse(format!("pages can't be shown now: {error}")));
    }
    let host = previews.pages().add(title, html).map_err(|error| refuse(error.to_string()))?;
    Ok(Shown {
        what: Showing::Page,
        task: None,
        title: title.to_owned(),
        url: Some(format!("http://{host}:{}/", snapshot.proxy_port)),
        path: None,
        line: None,
        by_nemo: true,
        finished: false,
    })
}

/// When each task last completed a turn, for those that aren't at work again.
fn completed(sessions: &[Session]) -> HashMap<String, DateTime<Utc>> {
    sessions
        .iter()
        .filter(|s| s.status == SessionStatus::Idle && !is_lead_chat(&s.chat_id))
        .filter_map(|s| s.last_turn_outcome.map(|outcome| (s, outcome)))
        .filter(|(_, outcome)| outcome.status == DoneStatus::Completed && !outcome.resumes)
        .map(|(s, outcome)| (s.chat_id.clone(), outcome.finished_at))
        .collect()
}

/// Shows the preview of each task that finishes, if it has one.
pub(crate) fn follow(
    mut sessions: watch::Receiver<Vec<Session>>,
    workspace: WeakWorkspaceHost,
    catalog: Catalog,
    nemo: Nemo,
) {
    let mut known = completed(&sessions.borrow_and_update());
    tokio::spawn(async move {
        while sessions.changed().await.is_ok() {
            let now = completed(&sessions.borrow_and_update());
            for (id, at) in now {
                if known.insert(id.clone(), at) == Some(at) {
                    continue;
                }
                let Some(workspace) = workspace.upgrade() else { return };
                let Ok(Some(task)) = workspace.chat(&id) else { continue };
                // What a task handed to another agent isn't a task of the person's.
                if task.parent_chat_id.as_deref().is_some_and(|parent| !is_lead_chat(parent)) || task.archived {
                    continue;
                }
                tokio::spawn(show_when_ready(task, at, catalog.clone(), nemo.clone(), sessions.clone()));
            }
        }
    });
}

async fn show_when_ready(
    task: Chat,
    at: DateTime<Utc>,
    catalog: Catalog,
    nemo: Nemo,
    sessions: watch::Receiver<Vec<Session>>,
) {
    let mut changes = catalog.subscribe();
    let found = tokio::time::timeout(PREVIEW_COMES, async {
        loop {
            changes.borrow_and_update();
            if let Ok(shown) = preview(&catalog, &task, &nemo) {
                return Some(shown);
            }
            changes.changed().await.ok()?;
        }
    });
    let Ok(Some(shown)) = found.await else { return };
    // Sent back to work meanwhile: its preview comes with the end of that.
    if completed(&sessions.borrow()).get(&task.id) == Some(&at) {
        nemo.show(Shown { finished: true, ..shown });
    }
}
