use std::{cell::{Cell, RefCell}, collections::BTreeMap, rc::Rc, time::Duration};

use serde_json::{Value as Json, json};
use zeron_proto::{HarnessId, HarnessUpdateFailureKind, HarnessUpdatePhase as Phase, HarnessUpdateStatus};
use zgx_script::{ScriptHost, Shared, Value};

use crate::auth::text;
use crate::engine::{self, rpc::{Rpc, Watch}};

const RETRY_MOST_SECS: u64 = 30;

#[derive(Default)]
struct Updates {
    shared: RefCell<Vec<Shared>>,
    statuses: RefCell<Vec<HarnessUpdateStatus>>,
    wait_reasons: RefCell<BTreeMap<String, String>>,
    connected: Cell<bool>,
    retries: Cell<u32>,
    rpc: RefCell<Option<Rpc>>,
    connection: Cell<u64>,
    watch: RefCell<Option<Watch>>,
}

thread_local! {
    static UPDATES: Rc<Updates> = Rc::new(Updates::default());
}

pub fn install(host: &ScriptHost) {
    let updates = UPDATES.with(Rc::clone);
    updates.shared.borrow_mut().push(host.shared("updates", updates.value()));
    if updates.shared.borrow().len() == 1 {
        let weak = Rc::downgrade(&updates);
        engine::get().on_connect(move |rpc| {
            if let Some(updates) = weak.upgrade() {
                updates.connected(rpc);
            }
        });
    }
    let a = updates;
    host.async_action("updates.run", move |args| {
        let a = a.clone();
        async move { a.run(args).await }
    });
}

impl Updates {
    fn connected(self: &Rc<Self>, rpc: &Rpc) {
        self.connection.set(self.connection.get() + 1);
        *self.rpc.borrow_mut() = Some(rpc.clone());
        self.connected.set(false);
        self.retries.set(0);
        self.watch();
    }

    fn watch(self: &Rc<Self>) {
        let Some(rpc) = self.rpc.borrow().clone() else { return };
        let connection = self.connection.get();
        let (weak, ended) = (Rc::downgrade(self), Rc::downgrade(self));
        let watch = rpc.watch_ending(
            "WatchHarnessUpdates",
            json!({}),
            move |item| {
                if let Some(me) = weak.upgrade() {
                    me.heard(item);
                }
            },
            move |why| {
                if let Some(me) = ended.upgrade() {
                    me.ended(connection, &why);
                }
            },
        );
        *self.watch.borrow_mut() = Some(watch);
    }

    fn heard(&self, item: Json) {
        let wait_reasons = wait_reasons_of(&item);
        let Ok(statuses) = serde_json::from_value::<Vec<HarnessUpdateStatus>>(item) else { return };
        *self.statuses.borrow_mut() = statuses;
        *self.wait_reasons.borrow_mut() = wait_reasons;
        self.connected.set(true);
        self.retries.set(0);
        self.publish();
    }

    fn ended(self: &Rc<Self>, connection: u64, why: &str) {
        if self.connection.get() != connection {
            return;
        }
        self.connected.set(false);
        self.watch.borrow_mut().take();
        self.retries.set(self.retries.get() + 1);
        eprintln!("zeron-zgx: updates: the engine stopped answering: {why}");
        let wait = (1u64 << self.retries.get().min(5)).min(RETRY_MOST_SECS);
        self.publish();
        let me = self.clone();
        engine::get().spawn(async move {
            zgx::timer::sleep(Duration::from_secs(wait)).await;
            if me.connection.get() == connection && me.watch.borrow().is_none() {
                me.watch();
            }
        });
    }

    async fn run(&self, args: Value) -> Result<Value, String> {
        let field = |key: &str| args.field(key).map(text).unwrap_or_default();
        let method = method_of(&field("action")).ok_or("unknown")?;
        match engine::get().call(method, json!({ "harness": field("harness") })).await {
            Ok(_) => Ok(Value::Nil),
            Err(error) => {
                let error = error.to_string();
                eprintln!("zeron-zgx: updates: {method}: {error}");
                Err(error)
            }
        }
    }

    fn publish(&self) {
        let value = self.value();
        for shared in self.shared.borrow().iter() {
            shared.set(value.clone());
        }
    }

    fn value(&self) -> Value {
        let (connected, reasons) = (self.connected.get(), self.wait_reasons.borrow());
        let rows: Vec<Value> = self
            .statuses
            .borrow()
            .iter()
            .filter(|s| s.show_update_notice())
            .map(|s| agent_row(connected, &reasons, s))
            .collect();
        Value::record([("rows", Value::List(rows.into()))])
    }
}

fn wait_reasons_of(item: &Json) -> BTreeMap<String, String> {
    item.as_array()
        .into_iter()
        .flatten()
        .filter_map(|status| {
            let reason = status["waitReason"].as_str().filter(|r| !r.trim().is_empty())?;
            Some((status["harness"].as_str()?.to_owned(), reason.to_owned()))
        })
        .collect()
}

fn method_of(action: &str) -> Option<&'static str> {
    Some(match action {
        "update" | "retry" => "ApplyHarnessUpdate",
        "cancel" => "CancelHarnessUpdate",
        "check" => "CheckHarnessUpdates",
        _ => return None,
    })
}

fn agent_row(connected: bool, wait_reasons: &BTreeMap<String, String>, status: &HarnessUpdateStatus) -> Value {
    let harness = harness_wire(&status.harness);
    let mut fields = vec![
        ("id", Value::from(format!("agent:{harness}").as_str())),
        ("connected", Value::Bool(connected)),
        ("kind", Value::from("agent")),
        ("harness", Value::from(harness.as_str())),
        ("name", Value::from(agent_name(&status.harness))),
        ("phase", Value::from(phase_word(status.phase))),
        ("active", Value::Bool(active(status))),
    ];
    if let Some(mark) = crate::agents::glyph(&harness) {
        fields.push(("mark", Value::from(mark.as_str())));
    }
    if let Some(icon) = crate::agents::registry_icon(&harness) {
        fields.push(("agent_icon", Value::from(icon.as_str())));
    }
    if let Some(v) = &status.installed_version {
        fields.push(("installed", Value::from(v.as_str())));
    }
    if let Some(v) = &status.latest_version {
        fields.push(("latest", Value::from(v.as_str())));
    }
    let waiting = (status.phase == Phase::WaitingForIdle).then(|| wait_reasons.get(&harness).cloned()).flatten();
    if let Some(message) = waiting.or_else(|| message_of(status)) {
        fields.push(("message", Value::from(message.as_str())));
    }
    if let Some(action) = action_of(status) {
        fields.push(("action", Value::from(action)));
    }
    Value::record(fields)
}

fn harness_wire(harness: &HarnessId) -> String {
    serde_json::to_value(harness).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn agent_name(harness: &HarnessId) -> &str {
    match harness {
        HarnessId::ClaudeCode => "Claude Code",
        HarnessId::Codex => "Codex",
        HarnessId::Cursor => "Cursor",
        HarnessId::Devin => "Devin",
        HarnessId::Grok => "Grok",
        HarnessId::Hermes => "Hermes",
        HarnessId::Fx => "fx",
        HarnessId::Pi => "Pi",
        HarnessId::Omp => "Oh My Pi",
        HarnessId::Opencode => "OpenCode",
        HarnessId::Antigravity => "Antigravity",
        HarnessId::Muse => "Muse Code",
        HarnessId::Mock => "Mock",
        HarnessId::Registry(agent) => agent.registry_id(),
        HarnessId::Unrecognized(unknown) => unknown.slug(),
    }
}

fn phase_word(phase: Phase) -> &'static str {
    match phase {
        Phase::Available => "available",
        Phase::WaitingForIdle => "waiting",
        Phase::Preparing => "preparing",
        Phase::Downloading => "downloading",
        Phase::Installing => "installing",
        Phase::Verifying => "verifying",
        Phase::Updated => "updated",
        Phase::Failed => "failed",
        _ => "checking",
    }
}

fn active(status: &HarnessUpdateStatus) -> bool {
    matches!(
        status.phase,
        Phase::WaitingForIdle | Phase::Preparing | Phase::Downloading | Phase::Installing | Phase::Verifying
    )
}

fn install_failed(status: &HarnessUpdateStatus) -> bool {
    status.error.as_ref().is_some_and(|error| error.kind == HarnessUpdateFailureKind::Install)
}

fn action_of(status: &HarnessUpdateStatus) -> Option<&'static str> {
    match status.phase {
        Phase::Available if status.can_apply => Some("update"),
        Phase::Available => Some("steps"),
        Phase::WaitingForIdle | Phase::Preparing | Phase::Downloading => Some("cancel"),
        Phase::Failed if status.can_apply && install_failed(status) => Some("retry"),
        Phase::Failed => Some("check"),
        _ => None,
    }
}

fn message_of(status: &HarnessUpdateStatus) -> Option<String> {
    match status.phase {
        Phase::Downloading => status.progress.as_ref().and_then(|p| p.message.clone()),
        Phase::Failed => status.error.as_ref().map(|e| e.message.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(phase: &str, can_apply: bool) -> HarnessUpdateStatus {
        serde_json::from_value(json!({
            "harness": "codex", "phase": phase, "can_apply": can_apply,
            "canApply": can_apply, "installedVersion": "1.0", "latestVersion": "1.1",
            "installed_version": "1.0", "latest_version": "1.1",
        }))
        .unwrap()
    }

    #[test]
    fn a_row_offers_what_the_shipping_app_s_does() {
        assert_eq!(action_of(&status("available", true)), Some("update"));
        assert_eq!(action_of(&status("available", false)), Some("steps"));
        assert_eq!(action_of(&status("downloading", true)), Some("cancel"));
        assert_eq!(action_of(&status("installing", true)), None);
        assert_eq!(action_of(&status("failed", false)), Some("check"));
        assert!(active(&status("verifying", true)));
        assert!(!active(&status("available", true)));
    }

    #[test]
    fn an_agent_waiting_says_why_in_the_engine_s_words() {
        let item = json!([{ "harness": "codex", "phase": "waitingForIdle",
                            "waitReason": "Waiting for running chats to finish." },
                          { "harness": "grok", "phase": "available" }]);
        let reasons = wait_reasons_of(&item);
        assert_eq!(reasons.get("codex").map(String::as_str), Some("Waiting for running chats to finish."));
        assert_eq!(reasons.len(), 1);
        let mut waiting = status("available", true);
        waiting.phase = Phase::WaitingForIdle;
        assert_eq!(agent_row(true, &reasons, &waiting).field("message").map(text).as_deref(),
                   Some("Waiting for running chats to finish."));
        assert!(agent_row(true, &BTreeMap::new(), &waiting).field("message").is_none());
    }
}
