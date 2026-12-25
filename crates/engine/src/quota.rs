//! Tasks whose subscription ran out. A paused task keeps its worktree and its conversation and nothing goes on by itself:
//! the person has it carried on, by its own agent or another, now or once the quota is back. Helm never changes the
//! account an agent is signed in to.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use zeron_proto::bots::is_bot_chat;
use zeron_proto::{AgentAccountsSnapshot, Chat, ChatConfig, HarnessId, Session, cap_access, nemo::is_lead_chat};

use crate::delegation::{self, NewTask};
use crate::{AgentAccounts, DocHost, EngineError, HarnessRegistry, SessionsEngine, WorkspaceHost};

/// The furthest a wait may reach: past the longest window of a subscription.
const LONGEST_WAIT: chrono::Duration = chrono::Duration::days(8);
/// How often the clock is read again while something waits: a computer that slept doesn't miss its time by more.
const LOOK_EVERY: Duration = Duration::from_secs(60);
/// A subscription isn't always back at the very second it says.
const MARGIN: chrono::Duration = chrono::Duration::seconds(30);
const USED_UP: f32 = 0.99;

const GO_ON: &str = "Your quota ran out before you finished; it is back. Look at where the work stands, then finish what was asked.";
const TAKE_OVER: &str = "The agent working on this ran out of quota before finishing, and you take over. Its conversation is above and \
its work is in this folder. Look at where it stands, then finish what was asked, without starting over.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum When {
    Now,
    /// Once the quota is back.
    Later,
    /// Not by itself after all.
    Never,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Continue {
    pub chat_id: String,
    pub when: When,
    /// Another agent, for now only.
    #[serde(default)]
    pub harness: Option<HarnessId>,
    #[serde(default)]
    pub model: Option<String>,
    /// When to go on, for a quota whose return Helm doesn't know.
    #[serde(default)]
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Elsewhere {
    pub harness: HarnessId,
    pub name: String,
    /// None when it isn't known, which is not full.
    pub left_percent: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paused {
    pub harness: HarnessId,
    pub name: String,
    /// When the subscription comes back, if Helm knows.
    pub back_at: Option<DateTime<Utc>>,
    /// When the task goes on by itself, if the person chose to wait.
    pub waits_until: Option<DateTime<Utc>>,
    pub elsewhere: Vec<Elsewhere>,
}

pub struct Parts {
    pub sessions: SessionsEngine,
    pub doc_host: DocHost,
    pub workspace: WorkspaceHost,
    pub registry: Arc<HarnessRegistry>,
    pub accounts: AgentAccounts,
    pub nemo: crate::nemo::Nemo,
}

#[derive(Clone)]
pub struct Quota {
    inner: Arc<Inner>,
}

struct Inner {
    path: PathBuf,
    waits: Mutex<BTreeMap<String, DateTime<Utc>>>,
    changed: Arc<tokio::sync::Notify>,
    parts: Parts,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn refuse(why: impl Into<String>) -> EngineError {
    EngineError::Other(why.into())
}

/// When what is used up of `harness` is all back.
fn back_at(accounts: &AgentAccountsSnapshot, harness: HarnessId) -> Option<DateTime<Utc>> {
    let account = accounts.accounts.iter().find(|a| a.harness == harness && a.active)?;
    let used_up = account.usage_windows.iter().filter(|w| w.used_fraction >= USED_UP);
    used_up.map(|w| w.resets_at).collect::<Option<Vec<_>>>()?.into_iter().max()
}

impl Quota {
    pub fn open(store_root: &Path, parts: Parts) -> Self {
        let path = store_root.join("quota-waits.json");
        let waits = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::error!(%error, "the tasks waiting for their quota couldn't be read");
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        };
        Self {
            inner: Arc::new(Inner { path, waits: Mutex::new(waits), changed: Arc::default(), parts }),
        }
    }

    fn set_wait(&self, chat: &str, at: Option<DateTime<Utc>>) -> Result<(), EngineError> {
        {
            let mut waits = lock(&self.inner.waits);
            if waits.get(chat).copied() == at {
                return Ok(());
            }
            let mut next = waits.clone();
            match at {
                Some(at) => next.insert(chat.to_owned(), at),
                None => next.remove(chat),
            };
            let bytes = serde_json::to_vec_pretty(&next).map_err(|e| refuse(e.to_string()))?;
            crate::private_file::write_private_atomic(&self.inner.path, &bytes)?;
            *waits = next;
        }
        self.inner.changed.notify_one();
        Ok(())
    }

    fn sessions(&self) -> Vec<Session> {
        let parts = &self.inner.parts;
        parts.workspace.merged_sessions(&parts.sessions.watch_sessions())
    }

    fn is_paused(&self, chat: &str) -> bool {
        self.sessions().iter().any(|s| s.chat_id == chat && s.paused_for_quota())
    }

    /// The chat when it is a paused task; none when it is anything else.
    fn paused_chat(&self, chat: &str) -> Result<Option<(Chat, ChatConfig)>, EngineError> {
        // A Bot's conversation isn't a Task, but a Bot still uses the same pause and continue behaviour.
        let row = self
            .inner
            .parts
            .workspace
            .chat(chat)?
            .filter(|c| !c.archived && (!is_lead_chat(&c.id) || is_bot_chat(&c.id)));
        Ok(row
            .and_then(|c| c.config.clone().map(|config| (c, config)))
            .filter(|(c, _)| self.is_paused(&c.id)))
    }

    pub async fn paused(&self, chat: &str) -> Result<Option<Paused>, EngineError> {
        let Some((_, config)) = self.paused_chat(chat)? else {
            return Ok(None);
        };
        let registry = self.inner.parts.registry.clone();
        let agents = tokio::task::spawn_blocking(move || registry.descriptors_for(false))
            .await
            .map_err(|e| refuse(e.to_string()))?;
        let accounts = &self.inner.parts.accounts;
        let mut known = accounts.list(false).await.unwrap_or_default();
        if back_at(&known, config.harness).is_none() {
            // What was read before the quota ran out doesn't say when it comes back.
            known = accounts.list(true).await.unwrap_or(known);
        }
        let left = |harness: HarnessId| {
            let account = known.accounts.iter().find(|a| a.harness == harness && a.active)?;
            Some(account.left_fraction())
        };
        let elsewhere = agents
            .iter()
            .filter(|d| d.id != config.harness && d.installed && d.enabled.unwrap_or(true))
            .filter_map(|d| {
                let left = left(d.id)?;
                (left.is_none_or(|left| left > 1.0 - USED_UP)).then(|| Elsewhere {
                    harness: d.id,
                    name: d.name.clone(),
                    left_percent: left.map(|left| (f64::from(left) * 100.0).round() as i64),
                })
            })
            .collect();
        Ok(Some(Paused {
            harness: config.harness,
            name: agents
                .iter()
                .find(|d| d.id == config.harness)
                .map_or_else(|| config.harness.as_str().to_owned(), |d| d.name.clone()),
            back_at: back_at(&known, config.harness).filter(|at| *at > Utc::now()),
            waits_until: lock(&self.inner.waits).get(chat).copied(),
            elsewhere,
        }))
    }

    /// What the person chose for a paused task. Answers how it stands then: none once it goes on.
    pub async fn go_on(&self, p: Continue) -> Result<Option<Paused>, EngineError> {
        let Some((_, config)) = self.paused_chat(&p.chat_id)? else {
            return Err(refuse("This task isn't paused for want of quota"));
        };
        match p.when {
            When::Never => self.set_wait(&p.chat_id, None)?,
            When::Later => {
                let at = match p.at {
                    Some(at) => at,
                    None => {
                        self.paused(&p.chat_id)
                            .await?
                            .and_then(|paused| paused.back_at)
                            .ok_or_else(|| refuse("Helm doesn't know when this subscription comes back: say when to go on"))?
                            + MARGIN
                    }
                };
                let now = Utc::now();
                if at < now || at > now + LONGEST_WAIT {
                    return Err(refuse("A task waits for a time within the next eight days"));
                }
                self.set_wait(&p.chat_id, Some(at))?;
            }
            When::Now => {
                let other = p.harness.filter(|h| *h != config.harness);
                let next = match (other, p.model) {
                    (Some(harness), model) => Some(self.handed_to(harness, model, &config)?),
                    (None, Some(model)) => Some(ChatConfig { model: Some(model), ..config }),
                    (None, None) => None,
                };
                self.resume(&p.chat_id, next, if other.is_some() { TAKE_OVER } else { GO_ON }).await?;
                self.set_wait(&p.chat_id, None)?;
                return Ok(None);
            }
        }
        self.paused(&p.chat_id).await
    }

    /// The same task for another agent, which may do no more than the first.
    fn handed_to(&self, harness: HarnessId, model: Option<String>, from: &ChatConfig) -> Result<ChatConfig, EngineError> {
        let agent = self
            .inner
            .parts
            .registry
            .descriptors()
            .into_iter()
            .find(|d| d.id == harness && d.installed && d.enabled.unwrap_or(true))
            .ok_or_else(|| refuse(format!("{} isn't ready on this computer", harness.as_str())))?;
        let access = from.access.honored_by(&agent.access_modes);
        let access = access
            .filter(|access| !cap_access((from.sandbox, *access), (from.sandbox, from.access)).2)
            .ok_or_else(|| {
                refuse(format!("{} can't work with what this task is allowed ({})", agent.name, from.access.label()))
            })?;
        Ok(ChatConfig {
            harness,
            model,
            reasoning: None,
            unrecognized_reasoning: None,
            unrecognized_sandbox: None,
            model_options: Default::default(),
            sandbox: from.sandbox,
            access,
            plan: from.plan && agent.supports_plan,
        })
    }

    async fn resume(&self, chat: &str, config: Option<ChatConfig>, words: &str) -> Result<(), EngineError> {
        let parts = &self.inner.parts;
        let Some(row) = parts.workspace.chat(chat)? else {
            return Err(refuse("no such task"));
        };
        let message_id = format!("continued-{}", uuid::Uuid::new_v4());
        let nemo = self.follow(&row, config.as_ref(), &message_id)?;
        let sent = match parts.doc_host.deliver_as(chat, &message_id, words, config).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(refuse("The task is busy")),
            Err(error) => Err(error),
        };
        if let (Err(_), Some(nemo)) = (&sent, nemo) {
            parts.sessions.delegations().never_sent(&nemo, chat);
        }
        sent
    }

    /// Has Nemo told how a task it started ends, whoever had it carried on. Gives Nemo's conversation.
    fn follow(&self, task: &Chat, config: Option<&ChatConfig>, message_id: &str) -> Result<Option<String>, EngineError> {
        let parts = &self.inner.parts;
        if !parts.nemo.started(&task.id) {
            return Ok(None);
        }
        let Some(nemo) = crate::nemo::conversation(&parts.workspace, parts.doc_host.device_id())? else {
            return Ok(None);
        };
        let config = config.or(task.config.as_ref());
        parts
            .sessions
            .delegations()
            .register(NewTask {
                parent_turn_id: format!("continued-{}", uuid::Uuid::new_v4()),
                parent_chat_id: nemo.id.clone(),
                child_chat_id: task.id.clone(),
                target_device_id: task.device_id.clone(),
                message_id: message_id.to_owned(),
                harness: config.map_or_else(|| parts.doc_host.harness_for(&task.id), |c| c.harness),
                model: config.and_then(|c| c.model.clone()),
                title: task.title.clone().unwrap_or_default(),
                mode: Default::default(),
                completion_wake: Default::default(),
                baseline: delegation::baseline_of(&self.sessions(), task),
            })
            .map_err(refuse)?;
        Ok(Some(nemo.id))
    }

    pub(crate) fn spawn(&self) {
        let inner = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                let Some(this) = inner.upgrade().map(|inner| Quota { inner }) else {
                    return;
                };
                let wait = this.look().await;
                let changed = this.inner.changed.clone();
                // Nothing of the engine is held while there is nothing to do.
                drop(this);
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = changed.notified() => {}
                }
            }
        });
    }

    /// Goes on with the tasks whose time has come. Answers how long until the next.
    async fn look(&self) -> Duration {
        let waits = lock(&self.inner.waits).clone();
        let mut next = LOOK_EVERY;
        for (chat, at) in waits {
            let left = at - Utc::now();
            if left > chrono::Duration::zero() {
                next = next.min(left.to_std().unwrap_or(LOOK_EVERY));
                continue;
            }
            // Gone on with, archived or deleted since: there is nothing left to wait for.
            let paused = matches!(self.paused_chat(&chat), Ok(Some(_)));
            if paused && let Err(error) = self.resume(&chat, None, GO_ON).await {
                tracing::warn!(%chat, %error, "a task whose quota is back couldn't go on");
            }
            if let Err(error) = self.set_wait(&chat, None) {
                tracing::warn!(%chat, %error, "a wait couldn't be forgotten");
                next = LOOK_EVERY;
            }
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn accounts(windows: serde_json::Value) -> AgentAccountsSnapshot {
        serde_json::from_value(json!({ "warnings": [], "accounts": [{
            "id": "a", "harness": "codex", "email": null, "planLabel": null, "active": true, "usageWindows": windows,
        }] }))
        .unwrap()
    }

    #[test]
    fn a_subscription_is_back_when_all_that_ran_out_is() {
        let at = |windows| back_at(&accounts(windows), HarnessId::Codex).map(|at| at.to_rfc3339());
        let (soon, late) = ("2027-01-01T10:00:00+00:00", "2027-01-05T10:00:00+00:00");
        assert_eq!(
            at(json!([
                { "label": "5h", "usedFraction": 1.0, "resetsAt": soon },
                { "label": "Week", "usedFraction": 0.6, "resetsAt": late },
            ])),
            Some(soon.to_owned())
        );
        assert_eq!(
            at(json!([
                { "label": "5h", "usedFraction": 1.0, "resetsAt": soon },
                { "label": "Week", "usedFraction": 1.0, "resetsAt": late },
            ])),
            Some(late.to_owned())
        );
        assert_eq!(at(json!([{ "label": "5h", "usedFraction": 0.6, "resetsAt": soon }])), None);
        assert_eq!(at(json!([{ "label": "5h", "usedFraction": 1.0, "resetsAt": null }])), None, "unknown is said to be");
        assert_eq!(back_at(&accounts(json!([])), HarnessId::ClaudeCode), None);
    }
}
