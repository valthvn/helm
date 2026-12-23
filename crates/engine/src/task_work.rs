//! What a task made in its own worktree, and what the person does with it:
//! keep it (merged into the project's current branch) or discard it. The
//! project's files are only ever moved by one fast-forward that git itself
//! refuses when it would touch uncommitted work, so nothing there is lost.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::repos::Repos;

/// Left in the git directory of every worktree Helm makes, so one the person
/// made themselves is never merged or removed.
const MARK: &str = "helm-task";

/// One keep or discard at a time: two merges into a project would race.
static SETTLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskWork {
    /// The task works in a worktree Helm made for it.
    pub isolated: bool,
    /// The project's current branch, where keeping would put the work.
    pub into: Option<String>,
    pub files: usize,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Kept {
    Kept { into: String, files: usize },
    /// The project and the task changed the same lines. Nothing was touched.
    Conflict { into: String, files: Vec<String> },
    /// The project has uncommitted work in files the task changed too. Nothing was touched.
    Blocked { into: String, files: Vec<String> },
}

fn other(message: impl Into<String>) -> EngineError {
    EngineError::Other(message.into())
}

const PUSH_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

async fn run(cwd: &Path, env: &[(&str, String)], args: &[&str]) -> Result<Output, EngineError> {
    let mut cmd = tokio::process::Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.as_std_mut().creation_flags(0x08000000);
        cmd.args(["-c", "core.longpaths=true"]);
    }
    cmd.current_dir(cwd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .envs(env.iter().map(|(name, value)| (*name, value)))
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    cmd.output()
        .await
        .map_err(|e| other(format!("git {args:?} in {} failed to start: {e}", cwd.display())))
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn failure(args: &[&str], output: &Output) -> EngineError {
    let why = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if why.is_empty() {
        other(format!("git {} failed ({})", args.first().unwrap_or(&"?"), output.status))
    } else {
        other(format!("git: {why}"))
    }
}

async fn git(cwd: &Path, env: &[(&str, String)], args: &[&str]) -> Result<String, EngineError> {
    let output = run(cwd, env, args).await?;
    if output.status.success() {
        Ok(said(&output))
    } else {
        Err(failure(args, &output))
    }
}

async fn ok(cwd: &Path, args: &[&str]) -> bool {
    run(cwd, &[], args).await.is_ok_and(|output| output.status.success())
}

fn nul_list(text: &str) -> Vec<String> {
    text.split('\0').filter(|part| !part.is_empty()).map(str::to_string).collect()
}

/// The person's own name on the commit, or Helm's where git knows none.
async fn identity(cwd: &Path) -> Vec<(&'static str, String)> {
    let mut env = Vec::new();
    for (ident, name, email) in [
        ("GIT_AUTHOR_IDENT", "GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL"),
        ("GIT_COMMITTER_IDENT", "GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL"),
    ] {
        if !ok(cwd, &["var", ident]).await {
            env.push((name, "Helm".to_string()));
            env.push((email, "helm@localhost".to_string()));
        }
    }
    env
}

async fn commit(
    cwd: &Path,
    tree: &str,
    parents: &[&str],
    message: &str,
) -> Result<String, EngineError> {
    let mut args = vec!["commit-tree", tree];
    for parent in parents {
        args.extend(["-p", parent]);
    }
    args.extend(["-m", message]);
    git(cwd, &identity(cwd).await, &args).await
}

/// Everything in the worktree as one commit, uncommitted and untracked files
/// included, without moving its branch, index or files.
async fn snapshot(worktree: &Path, message: &str) -> Result<String, EngineError> {
    let head = git(worktree, &[], &["rev-parse", "HEAD"]).await?;
    if git(worktree, &[], &["status", "--porcelain", "--untracked-files=all"]).await?.is_empty() {
        return Ok(head);
    }
    if !git(worktree, &[], &["ls-files", "-u"]).await?.is_empty() {
        return Err(other("This task stopped in the middle of a merge. Ask it to finish the merge first."));
    }
    let git_dir = PathBuf::from(git(worktree, &[], &["rev-parse", "--absolute-git-dir"]).await?);
    let index = git_dir.join(format!("helm-index-{}", uuid::Uuid::new_v4()));
    let _ = tokio::fs::copy(git_dir.join("index"), &index).await;
    let env = [("GIT_INDEX_FILE", index.to_string_lossy().into_owned())];
    let made = async {
        git(worktree, &env, &["add", "--all", ":/"]).await?;
        // A repository made inside the worktree would be kept as a bare pointer to files about to go.
        let raw = git(worktree, &env, &["diff-index", "--cached", "--raw", "--no-renames", "HEAD"]).await?;
        if let Some(line) = raw.lines().find(|line| line.starts_with(":000000 160000")) {
            let path = line.split('\t').nth(1).unwrap_or_default();
            return Err(other(format!(
                "{path} is a Git repository of its own. Move it out of the task before keeping the work."
            )));
        }
        git(worktree, &env, &["write-tree"]).await
    }
    .await;
    let _ = tokio::fs::remove_file(&index).await;
    let tree = made?;
    if tree == git(worktree, &[], &["rev-parse", "HEAD^{tree}"]).await? {
        return Ok(head);
    }
    commit(worktree, &tree, &[&head], message).await
}

impl Repos {
    pub(crate) async fn mark_task_worktree(&self, worktree: &Path) -> Result<(), EngineError> {
        let git_dir = git(worktree, &[], &["rev-parse", "--absolute-git-dir"]).await?;
        std::fs::write(Path::new(&git_dir).join(MARK), "")?;
        Ok(())
    }

    /// Whether Helm made this worktree, from this project's repository.
    pub async fn is_task_worktree(&self, project: &Path, worktree: &Path) -> bool {
        if !worktree.join(".git").is_file() {
            return false;
        }
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let (Ok(git_dir), Ok(theirs), Ok(ours)) = (
            git(worktree, &[], &["rev-parse", "--absolute-git-dir"]).await,
            git(worktree, &[], &args).await,
            git(project, &[], &args).await,
        ) else {
            return false;
        };
        Path::new(&git_dir).join(MARK).is_file()
            && same_file::is_same_file(&theirs, &ours).unwrap_or(false)
    }

    pub async fn task_work(&self, project: &Path, worktree: &Path) -> Result<TaskWork, EngineError> {
        if !self.is_task_worktree(project, worktree).await {
            return Ok(TaskWork::default());
        }
        let into = git(project, &[], &["symbolic-ref", "--short", "-q", "HEAD"]).await.ok();
        let made = snapshot(worktree, "Work in progress").await?;
        let here = git(project, &[], &["rev-parse", "HEAD"]).await?;
        let range = format!("{here}...{made}");
        let stat = git(worktree, &[], &["diff", "--numstat", "--no-renames", "-z", &range]).await?;
        let mut work = TaskWork { isolated: true, into, ..Default::default() };
        for row in nul_list(&stat) {
            let mut parts = row.splitn(3, '\t');
            work.files += 1;
            work.additions += parts.next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
            work.deletions += parts.next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        }
        Ok(work)
    }

    /// Merges the task's work into the project's current branch, then removes
    /// its worktree. Anything but [`Kept::Kept`] left both as they were.
    pub async fn keep_task(
        &self,
        project: &Path,
        worktree: &Path,
        title: &str,
    ) -> Result<Kept, EngineError> {
        let _one = SETTLING.lock().await;
        if !self.is_task_worktree(project, worktree).await {
            return Err(other("This task has no separate copy to keep."));
        }
        let into = git(project, &[], &["symbolic-ref", "--short", "-q", "HEAD"])
            .await
            .map_err(|_| other("The project isn't on a branch. Switch it to one, then keep the work."))?;
        let title = title.lines().next().unwrap_or_default().trim();
        let title = if title.is_empty() { "Task" } else { title };
        let made = snapshot(worktree, title).await?;
        let here = git(project, &[], &["rev-parse", "HEAD"]).await?;
        let files = nul_list(
            &git(project, &[], &["diff", "--name-only", "--no-renames", "-z", &format!("{here}...{made}")]).await?,
        );
        if !ok(project, &["merge-base", "--is-ancestor", &made, &here]).await {
            let target = if ok(project, &["merge-base", "--is-ancestor", &here, &made]).await {
                made
            } else {
                let args = ["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", &here, &made];
                let merged = run(project, &[], &args).await?;
                let mut lines = nul_list(&said(&merged));
                match merged.status.code() {
                    Some(0) if !lines.is_empty() => {
                        let tree = lines.remove(0);
                        commit(project, &tree, &[&here, &made], &format!("Merge task: {title}")).await?
                    }
                    Some(1) if !lines.is_empty() => {
                        lines.remove(0);
                        return Ok(Kept::Conflict { into, files: lines });
                    }
                    _ => return Err(failure(&args, &merged)),
                }
            };
            let args = ["merge", "--ff-only", "--no-autostash", "--no-overwrite-ignore", "--quiet", &target];
            let moved = run(project, &[], &args).await?;
            if !moved.status.success() {
                let theirs: BTreeSet<String> = files.into_iter().collect();
                let mut dirty = nul_list(&git(project, &[], &["diff", "--name-only", "--no-renames", "-z", "HEAD"]).await?);
                dirty.extend(nul_list(
                    &git(project, &[], &["ls-files", "--others", "--full-name", "-z", ":/"]).await?,
                ));
                dirty.retain(|path| theirs.contains(path));
                if dirty.is_empty() {
                    return Err(failure(&args, &moved));
                }
                return Ok(Kept::Blocked { into, files: dirty });
            }
        }
        self.delete_worktree(project, worktree).await?;
        Ok(Kept::Kept { into, files: files.len() })
    }

    pub async fn discard_task(&self, project: &Path, worktree: &Path) -> Result<(), EngineError> {
        let _one = SETTLING.lock().await;
        if !self.is_task_worktree(project, worktree).await {
            return Err(other("This task has no separate copy to discard."));
        }
        self.delete_worktree(project, worktree).await
    }

    /// Sends the project's current branch to its remote, never by force. Returns the branch.
    pub async fn push_project(&self, project: &Path) -> Result<String, EngineError> {
        let Ok(branch) = git(project, &[], &["symbolic-ref", "--short", "HEAD"]).await else {
            return Err(other("The project isn't on a branch, so there is nothing to push."));
        };
        let push = async {
            if ok(project, &["rev-parse", "--abbrev-ref", "@{upstream}"]).await {
                return git(project, &[], &["push", "--quiet"]).await;
            }
            let remotes = git(project, &[], &["remote"]).await?;
            let remotes: Vec<&str> = remotes.lines().collect();
            let remote = match remotes.as_slice() {
                [] => return Err(other("The project has no remote to push to.")),
                [one] => *one,
                many if many.contains(&"origin") => "origin",
                _ => return Err(other(format!("Several remotes, and {branch} follows none of them: push it once yourself."))),
            };
            git(project, &[], &["push", "--quiet", "--set-upstream", remote, &branch]).await
        };
        match tokio::time::timeout(PUSH_LIMIT, push).await {
            Ok(done) => done.map(|_| branch),
            Err(_) => Err(other("The remote didn't answer in time.")),
        }
    }

    /// Gives a task whose worktree is gone a new one at the same place, so its
    /// agent goes on where it was: from its branch when that is still there,
    /// else from the project's current state. Returns the branch.
    pub async fn restore_task_worktree(
        &self,
        project: &Path,
        worktree: &Path,
        branch: &str,
    ) -> Result<String, EngineError> {
        let _one = SETTLING.lock().await;
        if let Some(parent) = worktree.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let path = worktree.to_string_lossy().into_owned();
        git(project, &[], &["worktree", "prune"]).await?;
        let known = format!("refs/heads/{branch}");
        if ok(project, &["show-ref", "--verify", "--quiet", &known]).await {
            git(project, &[], &["worktree", "add", &path, branch]).await?;
        } else {
            git(project, &[], &["worktree", "add", "-b", branch, &path, "HEAD"]).await?;
        }
        self.mark_task_worktree(worktree).await?;
        Ok(branch.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place {
        _dir: tempfile::TempDir,
        repos: Repos,
        project: PathBuf,
    }

    async fn sh(cwd: &Path, args: &[&str]) -> String {
        git(cwd, &[], args).await.unwrap()
    }

    async fn place() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        sh(&project, &["init", "-q", "-b", "main"]).await;
        sh(&project, &["config", "user.name", "Test"]).await;
        sh(&project, &["config", "user.email", "test@example.test"]).await;
        std::fs::write(project.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(project.join("b.txt"), "b\n").unwrap();
        sh(&project, &["add", "."]).await;
        sh(&project, &["commit", "-qm", "init"]).await;
        let repos = Repos::with_worktrees_root(&root.join("data"), "device", root.join("worktrees"));
        Place { _dir: dir, repos, project }
    }

    impl Place {
        async fn task(&self) -> PathBuf {
            PathBuf::from(self.repos.create_worktree(&self.project, "main").await.unwrap().path)
        }
        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.project.join(name)).unwrap()
        }
    }

    #[tokio::test]
    async fn keeping_brings_committed_uncommitted_and_new_files_then_removes_the_worktree() {
        let p = place().await;
        let task = p.task().await;
        std::fs::write(task.join("b.txt"), "committed\n").unwrap();
        sh(&task, &["commit", "-qam", "step"]).await;
        std::fs::write(task.join("a.txt"), "one\n2\nthree\n").unwrap();
        std::fs::write(task.join("new.txt"), "new\n").unwrap();
        std::fs::write(p.project.join("mine.txt"), "uncommitted\n").unwrap();

        let work = p.repos.task_work(&p.project, &task).await.unwrap();
        assert_eq!((work.isolated, work.files, work.additions, work.deletions), (true, 3, 3, 2));
        assert_eq!(work.into.as_deref(), Some("main"));

        let kept = p.repos.keep_task(&p.project, &task, "Tidy the files\nmore").await.unwrap();
        assert_eq!(kept, Kept::Kept { into: "main".into(), files: 3 });
        assert_eq!((p.read("a.txt"), p.read("b.txt"), p.read("new.txt")), ("one\n2\nthree\n".into(), "committed\n".into(), "new\n".into()));
        assert_eq!(p.read("mine.txt"), "uncommitted\n");
        assert_eq!(sh(&p.project, &["log", "-1", "--format=%s"]).await, "Tidy the files");
        assert_eq!(sh(&p.project, &["status", "--porcelain"]).await, "?? mine.txt");
        assert!(!task.exists());
        assert_eq!(sh(&p.project, &["branch", "--format=%(refname:short)"]).await, "main");
    }

    #[tokio::test]
    async fn keeping_merges_with_what_the_project_did_meanwhile() {
        let p = place().await;
        let task = p.task().await;
        std::fs::write(task.join("a.txt"), "one\ntwo\n3\n").unwrap();
        std::fs::write(p.project.join("b.txt"), "project\n").unwrap();
        sh(&p.project, &["commit", "-qam", "meanwhile"]).await;
        let kept = p.repos.keep_task(&p.project, &task, "Third").await.unwrap();
        assert_eq!(kept, Kept::Kept { into: "main".into(), files: 1 });
        assert_eq!((p.read("a.txt"), p.read("b.txt")), ("one\ntwo\n3\n".into(), "project\n".into()));
    }

    #[tokio::test]
    async fn a_conflict_leaves_both_sides_as_they_were() {
        let p = place().await;
        let task = p.task().await;
        std::fs::write(task.join("a.txt"), "one\ntask\nthree\n").unwrap();
        std::fs::write(p.project.join("a.txt"), "one\nproject\nthree\n").unwrap();
        sh(&p.project, &["commit", "-qam", "meanwhile"]).await;
        let heads = (sh(&p.project, &["rev-parse", "HEAD"]).await, sh(&task, &["rev-parse", "HEAD"]).await);
        let kept = p.repos.keep_task(&p.project, &task, "Second").await.unwrap();
        assert_eq!(kept, Kept::Conflict { into: "main".into(), files: vec!["a.txt".into()] });
        assert_eq!(heads, (sh(&p.project, &["rev-parse", "HEAD"]).await, sh(&task, &["rev-parse", "HEAD"]).await));
        assert_eq!(p.read("a.txt"), "one\nproject\nthree\n");
        assert_eq!(sh(&p.project, &["status", "--porcelain"]).await, "");
        assert_eq!(std::fs::read_to_string(task.join("a.txt")).unwrap(), "one\ntask\nthree\n");
        assert_eq!(sh(&task, &["status", "--porcelain"]).await, "M a.txt");
    }

    #[tokio::test]
    async fn uncommitted_work_in_the_project_is_never_overwritten() {
        let p = place().await;
        let task = p.task().await;
        std::fs::write(task.join("a.txt"), "task\n").unwrap();
        std::fs::write(task.join("new.txt"), "task\n").unwrap();
        std::fs::write(p.project.join("a.txt"), "mine\n").unwrap();
        std::fs::write(p.project.join("new.txt"), "mine\n").unwrap();
        // Even where the person has git stash for them on a merge.
        sh(&p.project, &["config", "merge.autostash", "true"]).await;
        let kept = p.repos.keep_task(&p.project, &task, "Both").await.unwrap();
        assert_eq!(kept, Kept::Blocked { into: "main".into(), files: vec!["a.txt".into(), "new.txt".into()] });
        assert_eq!((p.read("a.txt"), p.read("new.txt")), ("mine\n".into(), "mine\n".into()));
        assert!(task.join("new.txt").is_file());
    }

    #[tokio::test]
    async fn discarding_removes_the_worktree_and_its_branch_only() {
        let p = place().await;
        let task = p.task().await;
        std::fs::write(task.join("a.txt"), "task\n").unwrap();
        std::fs::write(p.project.join("a.txt"), "mine\n").unwrap();
        p.repos.discard_task(&p.project, &task).await.unwrap();
        assert!(!task.exists());
        assert_eq!(p.read("a.txt"), "mine\n");
        assert_eq!(sh(&p.project, &["branch", "--format=%(refname:short)"]).await, "main");
    }

    #[tokio::test]
    async fn a_worktree_the_person_made_is_left_alone() {
        let p = place().await;
        let own = p.project.with_file_name("own");
        sh(&p.project, &["worktree", "add", "-q", "-b", "own", &own.to_string_lossy()]).await;
        assert!(!p.repos.task_work(&p.project, &own).await.unwrap().isolated);
        assert!(p.repos.keep_task(&p.project, &own, "Own").await.is_err());
        assert!(p.repos.discard_task(&p.project, &own).await.is_err());
        assert!(p.repos.discard_task(&p.project, &p.project).await.is_err());
        assert!(own.join("a.txt").is_file());
    }

    #[tokio::test]
    async fn a_repository_inside_the_task_stops_the_keep() {
        let p = place().await;
        let task = p.task().await;
        let inner = task.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        sh(&inner, &["init", "-q"]).await;
        std::fs::write(inner.join("f"), "x").unwrap();
        sh(&inner, &["add", "."]).await;
        sh(&inner, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]).await;
        let said = p.repos.keep_task(&p.project, &task, "Inner").await.unwrap_err().to_string();
        assert!(said.contains("inner"), "{said}");
        assert!(inner.join("f").is_file());
    }

    #[tokio::test]
    async fn a_task_gone_on_with_after_it_was_settled_gets_its_place_back() {
        let p = place().await;
        let task = p.task().await;
        let branch = sh(&task, &["branch", "--show-current"]).await;
        std::fs::write(task.join("a.txt"), "task\n").unwrap();
        p.repos.keep_task(&p.project, &task, "First").await.unwrap();
        p.repos.restore_task_worktree(&p.project, &task, &branch).await.unwrap();
        assert_eq!(std::fs::read_to_string(task.join("a.txt")).unwrap(), "task\n");
        let work = p.repos.task_work(&p.project, &task).await.unwrap();
        assert_eq!((work.isolated, work.files), (true, 0));
    }
}
