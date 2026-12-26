pub(crate) mod catalog;
mod elicitation;
mod normalize;
pub mod npm_repair;
pub mod realtime;
mod recovery;
mod subagents;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use zeron_proto::{
    AccessMode, AgentEvent, DoneStatus, HarnessId, Model, ModelOption, ModelOptionChoice,
    ReasoningLevel, RunRequest, SlashCommand, SteeringMode, UserInputAnswer,
    UserInputQuestion,
};

use crate::jsonrpc::{Incoming, RpcClient, transport_lost};
use crate::process::{Child, Command, Stdio};
use crate::{Harness, HarnessError, RunControls};
use catalog::{REASONING_LEVELS, Sandbox, sandbox_mode, sandbox_policy_type, sandbox_policy_value, static_models, to_effort};
use normalize::{
    ChildRoute, Phase, ReasoningStream, delta_text, item_id, item_type, notification_thread_id,
    route_child_notification, settle_turn_error, turn_error_message, turn_id, usage_event,
};

pub fn resolve_codex_executable() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CODEX_EXECUTABLE").filter(|p| !p.is_empty()) {
        return crate::executable::validate_native_override(&PathBuf::from(p)).ok();
    }
    let mut extra = Vec::new();
    if let Some(home) = crate::executable::home_dir() {
        extra.push(home.join(".local").join("bin").join("codex"));
        extra.push(home.join(".codex").join("bin").join("codex"));
        extra.push(home.join(".npm-global").join("bin").join("codex"));
    }
    extra.push(PathBuf::from("/opt/homebrew/bin/codex"));
    extra.push(PathBuf::from("/usr/local/bin/codex"));
    crate::executable::find_on_paths("codex", extra)
}

fn plain_executable(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(rest) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
            return match rest.strip_prefix(r"UNC\") {
                Some(share) => PathBuf::from(format!(r"\\{share}")),
                None => PathBuf::from(rest),
            };
        }
    }
    path
}

const AGENT_TOOLS: [&str; 3] = [
    "features.multi_agent",
    "features.multi_agent_v2",
    "agents.enabled",
];

fn agent_tools_off() -> [(String, Value); 3] {
    AGENT_TOOLS.map(|key| (key.to_owned(), Value::Bool(false)))
}

/// Codex without a tool of its own: no shell, no patches, no web, no agents.
fn own_tools_off() -> serde_json::Map<String, Value> {
    let off = [
        "features.shell_tool",
        "features.unified_exec",
        "features.apply_patch_freeform",
        "features.apps",
        "features.browser_use",
        "features.computer_use",
        "features.js_repl",
        "features.image_generation",
        "features.memories",
    ];
    [
        ("project_doc_max_bytes".to_owned(), Value::from(0)),
        ("web_search".to_owned(), Value::from("disabled")),
    ]
    .into_iter()
    .chain(off.map(|key| (key.to_owned(), Value::Bool(false))))
    .chain(agent_tools_off())
    .collect()
}

/// Read only leaves Codex its shell, which its read-only sandbox holds, and closes what that sandbox doesn't.
fn beyond_reading_off() -> impl Iterator<Item = (String, Value)> {
    let off = ["apps", "browser_use", "computer_use", "js_repl", "image_generation", "memories"];
    off.into_iter()
        .map(|feature| (format!("features.{feature}"), Value::Bool(false)))
        .chain([("web_search".to_owned(), Value::from("disabled"))])
}

fn codex_mcp_overrides(mcp: &zeron_proto::McpServer) -> Vec<(String, Value)> {
    let key = |field: &str| format!("mcp_servers.{}.{field}", mcp.name);
    let transport = match &mcp.http {
        Some(http) => vec![
            (key("url"), http.url.clone().into()),
            (key("http_headers"), json!(http.headers)),
        ],
        None => vec![
            (key("command"), mcp.command.clone().into()),
            (key("args"), json!(mcp.args)),
            (key("env"), json!(mcp.env)),
        ],
    };
    transport.into_iter().chain([
        (key("default_tools_approval_mode"), "approve".into()),
        (key("tool_timeout_sec"), ZERON_TOOL_TIMEOUT_SECS.into()),
        (key("startup_timeout_sec"), 30.into()),
    ])
    .collect()
}

fn codex_extra_mcp_overrides(extras: &[zeron_proto::McpServer]) -> Vec<(String, Value)> {
    extras
        .iter()
        .flat_map(|mcp| {
            let key = |field: &str| format!("mcp_servers.{}.{field}", mcp.name);
            match &mcp.http {
                Some(http) => vec![
                    (key("url"), http.url.clone().into()),
                    (key("http_headers"), json!(http.headers)),
                    (key("startup_timeout_sec"), 30.into()),
                ],
                None => vec![
                    (key("command"), mcp.command.clone().into()),
                    (key("args"), json!(mcp.args)),
                    (key("env"), json!(mcp.env)),
                    (key("startup_timeout_sec"), 30.into()),
                ],
            }
        })
        .collect()
}

const PLUGIN_READ_BUDGET: Duration = Duration::from_millis(1500);

async fn plugin_mcp_servers_off(client: &RpcClient, cwd: &str) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + PLUGIN_READ_BUDGET;
    let installed = tokio::time::timeout_at(
        deadline,
        client.request("plugin/installed", json!({"cwds": [cwd]})),
    )
    .await
    .ok()?
    .ok()?;
    let mut reads: futures::stream::FuturesUnordered<_> = installed["marketplaces"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|marketplace| {
            let source = match marketplace["path"].as_str() {
                Some(path) => ("marketplacePath", path),
                None => ("remoteMarketplaceName", marketplace["name"].as_str().unwrap_or_default()),
            };
            marketplace["plugins"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|plugin| plugin["installed"] == true && plugin["enabled"] == true)
                .filter_map(move |plugin| {
                    let id = plugin["id"].as_str()?.to_owned();
                    let params = serde_json::Map::from_iter([
                        ("pluginName".to_owned(), plugin["name"].as_str()?.into()),
                        (source.0.to_owned(), source.1.into()),
                    ]);
                    let read = client.request_now("plugin/read", Value::Object(params));
                    Some(async move { (id, read.await) })
                })
        })
        .collect();
    let mut off = serde_json::Map::new();
    while let Ok(Some((id, read))) = tokio::time::timeout_at(deadline, reads.next()).await {
        let servers: serde_json::Map<String, Value> = read
            .ok()
            .as_ref()
            .and_then(|read| read["plugin"]["mcpServers"].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|name| (name.to_owned(), json!({"enabled": false})))
            .collect();
        if !servers.is_empty() {
            off.insert(id, json!({ "mcp_servers": servers }));
        }
    }
    (!off.is_empty()).then_some(Value::Object(off))
}

const ZERON_TOOL_TIMEOUT_SECS: u64 = 3600 + 120;

pub fn login_command(codex_home: &std::path::Path) -> Result<Command, HarnessError> {
    let exe = CodexHarness::new().resolve_executable()?;
    let mut cmd = Command::new(&exe);
    crate::compose_child_path(&mut cmd, &exe);
    cmd.arg("login").env("CODEX_HOME", codex_home);
    Ok(cmd)
}

pub struct CodexHarness {
    models_cache: crate::catalog::Catalog,
    executable: Option<PathBuf>,
    interrupt_grace: Duration,
    kill_grace: Duration,
    warm: std::sync::Mutex<std::collections::HashMap<String, WarmServer>>,
}

struct WarmServer {
    exe: PathBuf,
    cwd: String,
    env: std::collections::BTreeMap<String, String>,
    server: AppServer,
}

impl Default for CodexHarness {
    fn default() -> Self {
        Self {
            models_cache: crate::catalog::Catalog::default(),
            executable: None,
            interrupt_grace: Duration::from_secs(2),
            kill_grace: Duration::from_secs(3),
            warm: Default::default(),
        }
    }
}

impl CodexHarness {
    pub fn new() -> Self {
        Self::default()
    }

    async fn launch_executable(&self) -> Result<PathBuf, HarnessError> {
        let exe = plain_executable(
            self.resolve_executable()?
                .canonicalize()
                .map_err(HarnessError::Io)?,
        );
        if self.executable.is_none() {
            let probe = exe.clone();
            let version =
                tokio::task::spawn_blocking(move || crate::executable::binary_version(&probe))
                    .await
                    .ok()
                    .flatten();
            check_codex_version(version.as_ref())?;
        }
        Ok(exe)
    }

    pub fn with_executable(mut self, path: impl Into<PathBuf>) -> Self {
        self.executable = Some(path.into());
        self
    }

    pub fn with_graces(mut self, interrupt_grace: Duration, kill_grace: Duration) -> Self {
        self.interrupt_grace = interrupt_grace;
        self.kill_grace = kill_grace;
        self
    }

    fn resolve_executable(&self) -> Result<PathBuf, HarnessError> {
        if let Some(p) = &self.executable {
            return crate::executable::validate_native_override(p);
        }
        if let Some(p) = std::env::var_os("CODEX_EXECUTABLE")
            && !p.is_empty()
        {
            return crate::executable::validate_native_override(&PathBuf::from(p));
        }
        resolve_codex_executable().ok_or_else(|| {
            HarnessError::NotInstalled(
                "codex (searched PATH, the login shell's PATH, ~/.local/bin, \
                 ~/.codex/bin, ~/.npm-global/bin, /opt/homebrew/bin, /usr/local/bin, \
                 and fnm/nvm/volta/pnpm/bun install dirs; Windows also checks USERPROFILE \
                 and explicit NVM_SYMLINK/VOLTA_HOME/PNPM_HOME; set CODEX_EXECUTABLE \
                 to override)"
                    .into(),
            )
        })
    }

    async fn discover_skills(&self, cwd: Option<&std::path::Path>) -> Result<Value, HarnessError> {
        let exe = self.resolve_executable()?;
        let mut cmd = Command::new(&exe);
        cmd.arg("app-server");
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        crate::compose_child_path(&mut cmd, &exe);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = crate::process::spawn_agent(&mut cmd).map_err(|e| {
            crate::executable::spawn_error(e, cwd, || crate::executable::binary_hint(&exe))
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            shutdown_child(&mut child, self.kill_grace).await;
            return Err(HarnessError::Protocol("codex child has no stdio".into()));
        };
        let (client, _incoming) = RpcClient::new(stdin, stdout);
        let discovery = async {
            client
                .request(
                    "initialize",
                    json!({
                        "clientInfo": {
                            "name": "zeron-native",
                            "title": "Helm",
                            "version": env!("CARGO_PKG_VERSION"),
                        },
                        "capabilities": { "experimentalApi": true },
                    }),
                )
                .await?;
            client.notify("initialized", None);
            let params = cwd
                .map(|cwd| json!({ "cwds": [cwd], "forceReload": true }))
                .unwrap_or_else(|| json!({}));
            let skills = client.request("skills/list", params).await?;
            Ok::<Value, HarnessError>(skills)
        };
        let result = tokio::time::timeout(Duration::from_secs(10), discovery).await;
        client.close_stdin_for_teardown();
        shutdown_child(&mut child, self.kill_grace).await;
        match result {
            Ok(inner) => inner,
            Err(_) => Err(HarnessError::Protocol("command discovery timed out".into())),
        }
    }

    async fn discover_models(&self) -> Result<Vec<Model>, HarnessError> {
        let exe = self.resolve_executable()?;
        let mut cmd = Command::new(&exe);
        cmd.arg("app-server");
        crate::compose_child_path(&mut cmd, &exe);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = crate::process::spawn_agent(&mut cmd).map_err(|e| {
            crate::executable::spawn_error(e, None, || crate::executable::binary_hint(&exe))
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            shutdown_child(&mut child, self.kill_grace).await;
            return Err(HarnessError::Protocol("codex child has no stdio".into()));
        };
        let (client, _incoming) = RpcClient::new(stdin, stdout);
        let discovery = async {
            client
                .request(
                    "initialize",
                    json!({
                        "clientInfo": {
                            "name": "zeron-native",
                            "title": "Helm",
                            "version": env!("CARGO_PKG_VERSION"),
                        },
                        "capabilities": { "experimentalApi": true },
                    }),
                )
                .await?;
            client.notify("initialized", None);

            let mut models = Vec::new();
            let mut model_ids = HashSet::new();
            let mut seen_cursors = HashSet::new();
            let mut cursor: Option<String> = None;
            let mut default_model_id: Option<String> = None;
            loop {
                let mut params = json!({ "limit": 20, "includeHidden": false });
                if let Some(cursor) = cursor.as_deref() {
                    params["cursor"] = Value::String(cursor.to_owned());
                }
                let page = client.request("model/list", params).await?;
                if legacy_model_page(&page) {
                    tracing::warn!(binary_path = %exe.display(), binary_version = ?crate::executable::binary_version(&exe), "Model discovery response lacks hidden flags; CLI may be outdated");
                }
                let (page_models, next_cursor) = parse_model_list_page(&page);
                for (model, is_default) in page_models {
                    if model_ids.insert(model.id.clone()) {
                        if is_default && default_model_id.is_none() {
                            default_model_id = Some(model.id.clone());
                        }
                        models.push(model);
                    }
                }
                let Some(next) = next_cursor.filter(|next| !next.is_empty()) else {
                    break;
                };
                if !seen_cursors.insert(next.clone()) {
                    break;
                }
                cursor = Some(next);
            }

            if let Some(default_id) = default_model_id
                && let Some(index) = models.iter().position(|model| model.id == default_id)
                && index != 0
            {
                let default_model = models.remove(index);
                models.insert(0, default_model);
            }
            if models.is_empty() {
                return Err(crate::CatalogFailure {
                    code: crate::CatalogFailureCode::Failed,
                    message: "Codex returned an empty model catalog".into(),
                }
                .into());
            }
            Ok::<Vec<Model>, HarnessError>(models)
        };
        let result = tokio::time::timeout(Duration::from_secs(10), discovery).await;
        client.close_stdin_for_teardown();
        shutdown_child(&mut child, self.kill_grace).await;
        match result {
            Ok(inner) => inner,
            Err(_) => Err(HarnessError::Protocol("model discovery timed out".into())),
        }
    }
}

fn service_tier(request: &RunRequest) -> Option<String> {
    request
        .model_options
        .get("serviceTier")
        .and_then(Value::as_str)
        .filter(|t| *t != "default")
        .map(str::to_owned)
}

/// Supervised Bots get live web search without changing their sandbox or command approvals.
fn bot_web_search(request: &RunRequest, title_only: bool) -> Option<&'static str> {
    (!title_only
        && !request.orchestrates()
        && request.is_bot_run()
        && request.access == AccessMode::Supervised)
        .then_some("live")
}

fn permissions(access: AccessMode, title_only: bool) -> (&'static str, Sandbox) {
    match access {
        _ if title_only => ("never", Sandbox::ReadOnly),
        AccessMode::ReadOnly => ("never", Sandbox::ReadOnly),
        AccessMode::FullAccess => ("never", Sandbox::DangerFullAccess),
        AccessMode::Auto => ("on-request", Sandbox::WorkspaceWrite),
        AccessMode::AutoAcceptEdits => ("untrusted", Sandbox::WorkspaceWrite),
        AccessMode::Supervised => ("untrusted", Sandbox::ReadOnly),
    }
}

/// Codex may be set to run a thread otherwise than Helm asked: by a managed policy, or a version that dropped
/// `untrusted`. A thread that would ask less, or write more, doesn't start.
fn holds_to(thread: &Value, policy: &str, sandbox: Sandbox) -> Result<(), HarnessError> {
    let asks_less = policy == "untrusted"
        && thread["approvalPolicy"].as_str().is_some_and(|answered| answered != policy);
    let writes_more = [Sandbox::WorkspaceWrite, Sandbox::DangerFullAccess]
        .into_iter()
        .any(|wider| wider > sandbox && thread["sandbox"]["type"] == sandbox_policy_type(wider));
    if asks_less || writes_more {
        return Err(HarnessError::Protocol(
            "Codex would do more without asking than this Task allows, so Helm didn't start it. \
             Check Codex's own settings, or choose another access mode or agent."
                .into(),
        ));
    }
    Ok(())
}

fn approvals_reviewer(access: AccessMode, title_only: bool) -> Option<&'static str> {
    match access {
        _ if title_only => None,
        AccessMode::ReadOnly | AccessMode::FullAccess => None,
        AccessMode::Auto => Some("auto_review"),
        AccessMode::Supervised | AccessMode::AutoAcceptEdits => Some("user"),
    }
}

fn collaboration_mode(plan: bool, model: &str, effort: Option<&str>) -> Value {
    json!({
        "mode": if plan { "plan" } else { "default" },
        "settings": {
            "model": model,
            "reasoning_effort": effort,
            "developer_instructions": null,
        },
    })
}

fn reasoning_level(value: &str) -> Option<ReasoningLevel> {
    Some(match value {
        "minimal" => ReasoningLevel::Minimal,
        "low" => ReasoningLevel::Low,
        "medium" => ReasoningLevel::Medium,
        "high" => ReasoningLevel::High,
        "xhigh" => ReasoningLevel::XHigh,
        "max" => ReasoningLevel::Max,
        "ultra" => ReasoningLevel::Ultra,
        "persistent" => ReasoningLevel::Persistent,
        "ultracode" => ReasoningLevel::Ultracode,
        "ultrathink" => ReasoningLevel::Ultrathink,
        _ => return None,
    })
}

fn normalized_service_tier(value: &str) -> &str {
    match value {
        "priority" => "fast",
        other => other,
    }
}

fn service_tier_label(value: &str) -> String {
    match value {
        "fast" | "priority" => "Fast".into(),
        "flex" => "Flex".into(),
        "ultrafast" => "Ultra Fast".into(),
        other => other.to_owned(),
    }
}

fn model_service_tier(item: &Value) -> Option<ModelOption> {
    let mut choices = vec![ModelOptionChoice {
        id: "default".into(),
        label: "Standard".into(),
    }];
    let mut seen = HashSet::from(["default".to_owned()]);
    for tier in item
        .get("serviceTiers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(wire_id) = tier.get("id").and_then(Value::as_str) else {
            continue;
        };
        let id = normalized_service_tier(wire_id).to_owned();
        if !seen.insert(id.clone()) {
            continue;
        }
        let label = tier
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| service_tier_label(wire_id));
        choices.push(ModelOptionChoice { id, label });
    }
    for tier in item
        .get("additionalSpeedTiers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(wire_id) = tier.as_str() else {
            continue;
        };
        let id = normalized_service_tier(wire_id).to_owned();
        if seen.insert(id.clone()) {
            choices.push(ModelOptionChoice {
                id,
                label: service_tier_label(wire_id),
            });
        }
    }
    if choices.len() == 1 {
        return None;
    }
    let default_choice = item
        .get("defaultServiceTier")
        .and_then(Value::as_str)
        .map(normalized_service_tier)
        .filter(|id| seen.contains(*id))
        .unwrap_or("default")
        .to_owned();
    Some(ModelOption {
        id: "serviceTier".into(),
        label: "Service Tier".into(),
        choices,
        default_choice,
    })
}

fn legacy_model_page(page: &Value) -> bool {
    page.get("data")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            !items.is_empty() && items.iter().all(|item| item.get("hidden").is_none())
        })
}

fn parse_model_list_page(result: &Value) -> (Vec<(Model, bool)>, Option<String>) {
    let mut models = Vec::new();
    for item in result
        .get("data")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        if item.get("hidden").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(id) = item
            .get("model")
            .and_then(Value::as_str)
            .or_else(|| item.get("id").and_then(Value::as_str))
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let label = item
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or(id)
            .to_owned();
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|description| !description.is_empty())
            .map(str::to_owned);
        let description = match item
            .get("upgrade")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            Some(upgrade) => Some(format!(
                "{}(upgrade: {upgrade})",
                description.map(|d| format!("{d} ")).unwrap_or_default()
            )),
            None => description,
        };
        let reasoning_levels = item
            .get("supportedReasoningEfforts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|effort| {
                effort
                    .get("reasoningEffort")
                    .and_then(Value::as_str)
                    .or_else(|| effort.as_str())
                    .and_then(reasoning_level)
            })
            .collect();
        let options = model_service_tier(item).into_iter().collect();
        models.push((
            Model {
                default: false,
                id: id.to_owned(),
                label,
                provider: None,
                description,
                reasoning_levels,
                options,
            },
            item.get("isDefault").and_then(Value::as_bool) == Some(true),
        ));
    }
    let next_cursor = result
        .get("nextCursor")
        .and_then(Value::as_str)
        .map(str::to_owned);
    (models, next_cursor)
}

fn parse_skills(result: &Value) -> Vec<zeron_proto::invocation::Skill> {
    let mut seen = HashSet::new();
    result
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|group| {
            group
                .get("skills")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(|skill| {
            let name = skill.get("name")?.as_str()?;
            let path = skill.get("path")?.as_str()?;
            if !zeron_proto::invocation::valid_invocation_name(name)
                || !zeron_proto::invocation::valid_skill_path(path)
                || !seen.insert((name.to_owned(), path.to_owned()))
            {
                return None;
            }
            Some(zeron_proto::invocation::Skill {
                command: None,
                name: name.to_owned(),
                path: path.to_owned(),
                description: skill
                    .pointer("/interface/shortDescription")
                    .and_then(Value::as_str)
                    .or_else(|| skill.get("description").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned(),
                enabled: skill
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            })
        })
        .collect()
}

#[async_trait]
impl Harness for CodexHarness {
    fn id(&self) -> HarnessId {
        HarnessId::Codex
    }
    fn display_name(&self) -> &str {
        "Codex"
    }
    fn supports_steering(&self) -> bool {
        true
    }
    fn steering_mode(&self) -> SteeringMode {
        SteeringMode::StepBoundary
    }
    fn reasoning_levels(&self) -> &[ReasoningLevel] {
        REASONING_LEVELS
    }
    fn installed(&self) -> bool {
        self.resolve_executable().is_ok()
    }
    fn executable_path(&self) -> Option<PathBuf> {
        self.resolve_executable().ok()
    }
    fn deterministic_turn_end(&self) -> bool {
        true
    }
    fn stops_turn_in_place(&self) -> bool {
        true
    }
    fn supports_plan(&self) -> bool {
        true
    }
    fn same_runtime(&self, live: &RunRequest, next: &RunRequest) -> bool {
        live.cwd == next.cwd
            && live.model == next.model
            && to_effort(live.reasoning) == to_effort(next.reasoning)
            && service_tier(live) == service_tier(next)
            && live.access == next.access
            && live.plan == next.plan
            && live.code_mode == next.code_mode
            && live.zeron_mcp_only == next.zeron_mcp_only
            && live.system_instructions == next.system_instructions
            && live.disable_native_subagents == next.disable_native_subagents
    }
    fn reconfigures_in_place(&self, live: &RunRequest, next: &RunRequest) -> bool {
        let same_transport = (live.access == zeron_proto::AccessMode::FullAccess)
            == (next.access == zeron_proto::AccessMode::FullAccess);
        live.cwd == next.cwd
            && same_transport
            && live.access.is_read_only() == next.access.is_read_only()
            && live.code_mode == next.code_mode
            && live.zeron_mcp_only == next.zeron_mcp_only
            && (next.model.is_some() || live.model.is_none())
            && (to_effort(next.reasoning).is_some() || to_effort(live.reasoning).is_none())
            && (service_tier(next).is_some() || service_tier(live).is_none())
    }

    fn model_context(&self) -> Result<Option<crate::ModelContext>, HarnessError> {
        crate::model_context::context(self.id(), &self.resolve_executable()?, &[]).map(Some)
    }
    fn fallback_models(&self) -> Vec<Model> {
        static_models()
    }
    async fn model_catalog(&self, force: bool) -> Result<crate::ModelCatalog, HarnessError> {
        self.model_context()?.unwrap().log();
        self.models_cache
            .get_with(
                force,
                || self.model_context().map(|c| c.unwrap().key()),
                || self.discover_models(),
            )
            .await
    }
    async fn models(&self) -> Result<Vec<Model>, HarnessError> {
        self.resolve_executable()?;
        match self.model_catalog(false).await {
            Ok(catalog) => Ok(catalog.models),
            Err(error) if !crate::CatalogFailure::classify(&error).allows_stale() => Err(error),
            Err(error) => {
                tracing::warn!(%error, source = "static", "Model discovery failed");
                Ok(self.fallback_models())
            }
        }
    }

    async fn skills(
        &self,
        cwd: &std::path::Path,
    ) -> Result<Option<Vec<zeron_proto::invocation::Skill>>, HarnessError> {
        self.discover_skills(Some(cwd))
            .await
            .map(|value| Some(parse_skills(&value)))
    }

    async fn commands(&self) -> Result<Vec<SlashCommand>, HarnessError> {
        Ok(vec![
            SlashCommand {
                name: "compact".into(),
                description: "Compact this conversation's context".into(),
                input_hint: None,
            },
            SlashCommand {
                name: "review".into(),
                description: "Review uncommitted changes, or supply review instructions".into(),
                input_hint: Some("optional instructions".into()),
            },
        ])
    }

    async fn run(
        &self,
        request: RunRequest,
        controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        self.run_with_mode(request, controls, false, false, None).await
    }

    fn prewarms(&self) -> bool {
        true
    }

    async fn prewarm(&self, key: &str, request: RunRequest) -> Result<(), HarnessError> {
        self.discard_warm(key).await;
        let exe = self.launch_executable().await?;
        let mut server = spawn_app_server(&exe, &request)?;
        let mut opt_out = true;
        loop {
            let handshake = server.client.request("initialize", initialize_params(opt_out));
            let answered = tokio::time::timeout(WARM_HANDSHAKE, handshake)
                .await
                .unwrap_or_else(|_| {
                    Err(HarnessError::Protocol("codex app-server: initialize timed out".into()))
                });
            match answered {
                Ok(_) => break,
                Err(_) if !server.client.is_closed() && std::mem::take(&mut opt_out) => continue,
                Err(error) => {
                    server.client.close_stdin_for_teardown();
                    shutdown_child(&mut server.child, self.kill_grace).await;
                    return Err(error);
                }
            }
        }
        server.client.notify("initialized", None);
        let warm = WarmServer {
            exe,
            cwd: request.cwd.clone(),
            env: request.env.clone(),
            server,
        };
        let replaced = lock_warm(&self.warm).insert(key.to_owned(), warm);
        if let Some(old) = replaced {
            spawn_retire(old, self.kill_grace);
        }
        Ok(())
    }

    async fn run_warm(
        &self,
        key: &str,
        request: RunRequest,
        controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        let mut warm = lock_warm(&self.warm).remove(key);
        let alive = warm
            .as_mut()
            .is_some_and(|w| matches!(w.server.child.try_wait(), Ok(None)) && !w.server.client.is_closed());
        let exe = self.launch_executable().await.ok();
        let server = match warm {
            Some(w)
                if alive
                    && exe.as_ref() == Some(&w.exe)
                    && w.cwd == request.cwd
                    && w.env == request.env =>
            {
                Some(w.server)
            }
            Some(w) => {
                tracing::info!(target: "zeron_harness::codex", key, "warm start not used; starting afresh");
                spawn_retire(w, self.kill_grace);
                None
            }
            None => None,
        };
        self.run_with_mode(request, controls, false, false, server).await
    }

    async fn discard_warm(&self, key: &str) {
        let warm = lock_warm(&self.warm).remove(key);
        if let Some(warm) = warm {
            retire(warm, self.kill_grace).await;
        }
    }

    async fn start_idle(
        &self,
        request: RunRequest,
        controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        self.run_with_mode(request, controls, false, true, None).await
    }

    async fn run_title(
        &self,
        mut request: RunRequest,
        controls: RunControls,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        request.resume = None;
        request.worktree = None;
        request.attachments.clear();
        request.mcp = None;
        request.extra_mcp.clear();
        request.model_options.clear();
        request.access = AccessMode::Supervised;
        request.plan = false;
        request.system_instructions = None;
        request.disable_native_subagents = false;
        self.run_with_mode(request, controls, true, false, None).await
    }
}

fn lock_warm<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

const WARM_HANDSHAKE: Duration = Duration::from_secs(30);

async fn retire(warm: WarmServer, kill_grace: Duration) {
    let WarmServer { server, .. } = warm;
    let AppServer { mut child, client, .. } = server;
    client.close_stdin_for_teardown();
    shutdown_child(&mut child, kill_grace).await;
}

fn spawn_retire(warm: WarmServer, kill_grace: Duration) {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => {
            handle.spawn(retire(warm, kill_grace));
        }
        Err(_) => drop(warm),
    }
}

impl CodexHarness {
    async fn run_with_mode(
        &self,
        request: RunRequest,
        controls: RunControls,
        title_only: bool,
        idle: bool,
        warm: Option<AppServer>,
    ) -> Result<BoxStream<'static, Result<AgentEvent, HarnessError>>, HarnessError> {
        let native = command_request(&request.prompt, "")?;
        if native
            .as_ref()
            .is_some_and(|(method, _)| *method == "thread/compact/start")
            && request.resume.is_none()
        {
            return Err(HarnessError::Protocol(
                "/compact needs an existing Codex conversation".into(),
            ));
        }
        if native.is_some() && !request.attachments.is_empty() {
            return Err(HarnessError::Protocol(
                "Codex commands cannot include attachments; send them in a separate prompt".into(),
            ));
        }
        let exe = self.launch_executable().await?;
        let initialized = warm.is_some();
        let AppServer {
            child,
            client,
            incoming,
            stderr_tail,
        } = match warm {
            Some(server) => server,
            None => spawn_app_server(&exe, &request)?,
        };
        let (event_tx, event_rx) = mpsc::channel::<Result<AgentEvent, HarnessError>>(256);
        tokio::spawn(run_session(Session {
            title_only,
            idle,
            initialized,
            executable: exe,
            child,
            client,
            incoming,
            event_tx,
            controls,
            request,
            interrupt_grace: self.interrupt_grace,
            kill_grace: self.kill_grace,
            stderr_tail,
        }));

        Ok(futures::stream::unfold(event_rx, |mut rx| async move {
            rx.recv().await.map(|ev| (ev, rx))
        })
        .boxed())
    }
}

struct AppServer {
    child: Child,
    client: RpcClient,
    incoming: mpsc::Receiver<Incoming>,
    stderr_tail: crate::StderrTail,
}

fn spawn_app_server(exe: &Path, request: &RunRequest) -> Result<AppServer, HarnessError> {
    let mut cmd = Command::new(exe);
    cmd.arg("app-server");
    crate::compose_child_path(&mut cmd, exe);
    crate::apply_run_env(&mut cmd, &request.env);
    if !request.cwd.is_empty() {
        cmd.current_dir(&request.cwd);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = crate::process::spawn_agent(&mut cmd).map_err(|e| {
        let cwd = (!request.cwd.is_empty()).then(|| Path::new(&request.cwd));
        crate::executable::spawn_error(e, cwd, || crate::executable::binary_hint(exe))
    })?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| HarnessError::Protocol("codex child has no stdin".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| HarnessError::Protocol("codex child has no stdout".into()))?;
    let stderr_tail = crate::StderrTail::default();
    if let Some(stderr) = child.stderr.take() {
        let tail = stderr_tail.clone();
        tokio::spawn(async move {
            let mut lines = crate::lossy_lines::lossy_lines(stderr);
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!(target: "zeron_harness::codex", "stderr: {line}");
                tail.push(&line);
            }
            tail.close();
        });
    }
    let (client, incoming) = RpcClient::new(stdin, stdout);
    Ok(AppServer {
        child,
        client,
        incoming,
        stderr_tail,
    })
}

const STARTUP_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(8),
];

const OPTED_OUT_NOTIFICATIONS: &[&str] = &["turn/diff/updated", "item/fileChange/outputDelta"];

const MIN_CODEX_VERSION: semver::Version = semver::Version::new(0, 146, 0);

fn check_codex_version(version: Option<&semver::Version>) -> Result<(), HarnessError> {
    let release = version.map(|v| semver::Version::new(v.major, v.minor, v.patch));
    match (version, release) {
        (Some(version), Some(release)) if release < MIN_CODEX_VERSION => {
            Err(HarnessError::Protocol(format!(
                "Codex CLI {version} is too old; update it to {MIN_CODEX_VERSION} or newer \
                 (npm install -g @openai/codex@latest)"
            )))
        }
        _ => Ok(()),
    }
}

fn initialize_params(opt_out: bool) -> Value {
    let mut capabilities = json!({ "experimentalApi": true });
    if opt_out {
        capabilities["optOutNotificationMethods"] = json!(OPTED_OUT_NOTIFICATIONS);
    }
    json!({
        "clientInfo": {
            "name": "zeron-native",
            "title": "Helm",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "capabilities": capabilities,
    })
}

async fn setup_failure(
    error: HarnessError,
    client: &RpcClient,
    child: &mut Child,
    stderr_tail: &crate::StderrTail,
) -> String {
    if !client.is_closed() || !transport_lost(&error) {
        return error.to_string();
    }
    crash_report(child, stderr_tail).await
}

async fn crash_report(child: &mut Child, stderr_tail: &crate::StderrTail) -> String {
    stderr_tail.wait_closed().await;
    let status = match tokio::time::timeout(Duration::from_millis(500), child.wait()).await {
        Ok(Ok(status)) => Some(status),
        _ => child.try_wait().ok().flatten(),
    };
    crate::crash_message("codex app-server", status, stderr_tail)
}

fn resume_unrecoverable(error: &HarnessError) -> Option<&'static str> {
    let HarnessError::Protocol(message) = error else {
        return None;
    };
    if transport_lost(error) {
        return None;
    }
    let message = message.to_ascii_lowercase();
    let says = |needles: &[&str]| needles.iter().any(|needle| message.contains(needle));
    if says(&[
        "no rollout",
        "thread not found",
        "session not found",
        "conversation not found",
    ]) {
        Some("it isn't saved on this device")
    } else if says(&["failed to read thread", "rollout at"]) {
        if says(&[
            "os error",
            "permission denied",
            "locked",
            "busy",
            "too many open files",
            "timed out",
        ]) {
            None
        } else if message.contains("is empty") {
            Some("its saved history is empty")
        } else if says(&[
            "valid utf-8",
            "failed to parse",
            "parse error",
            "expected value",
            "eof while parsing",
            "invalid json",
        ]) {
            Some("its saved history couldn't be read")
        } else {
            None
        }
    } else if says(&["invalid session id", "invalid thread id"]) {
        Some("Codex doesn't recognize its id")
    } else {
        None
    }
}

async fn resume_thread(client: &RpcClient, params: Value) -> Result<Value, HarnessError> {
    match client.request("thread/resume", params.clone()).await {
        Err(HarnessError::Protocol(message)) if message.contains("is archived") => {
            tracing::info!(
                target: "zeron_harness::codex",
                "thread/resume: thread archived; unarchiving it"
            );
            client
                .request(
                    "thread/unarchive",
                    json!({ "threadId": params["threadId"] }),
                )
                .await?;
            client.request("thread/resume", params).await
        }
        other => other,
    }
}

struct Session {
    executable: PathBuf,
    title_only: bool,
    idle: bool,
    initialized: bool,
    child: Child,
    client: RpcClient,
    incoming: mpsc::Receiver<Incoming>,
    event_tx: mpsc::Sender<Result<AgentEvent, HarnessError>>,
    controls: RunControls,
    request: RunRequest,
    interrupt_grace: Duration,
    kill_grace: Duration,
    stderr_tail: crate::StderrTail,
}

#[derive(Default)]
struct TurnRouter {
    active: Option<String>,
    announced: bool,
    completed: VecDeque<String>,
}

impl TurnRouter {
    fn is_completed(&self, id: &str) -> bool {
        self.completed.iter().any(|c| c == id)
    }

    fn note_started(&mut self, id: String) {
        if id.is_empty() || self.is_completed(&id) {
            return;
        }
        if let Some(prev) = self.active.take()
            && prev != id
        {
            self.remember_completed(prev);
        }
        self.active = Some(id);
        self.announced = true;
    }

    fn note_completed(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.remember_completed(id.to_owned());
        if self.active.as_deref() == Some(id) {
            self.active = None;
            self.announced = false;
        }
    }

    fn adopt_started(&mut self, id: String) {
        if self.active.is_some() || id.is_empty() || self.is_completed(&id) {
            return;
        }
        self.active = Some(id);
        self.announced = false;
    }

    fn settles(&self, id: &str) -> bool {
        id.is_empty() || (!self.is_completed(id) && self.active.as_deref().is_none_or(|a| a == id))
    }

    fn remember_completed(&mut self, id: String) {
        self.completed.push_back(id);
        while self.completed.len() > 32 {
            self.completed.pop_front();
        }
    }
}

fn new_message_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn rotate(id: &mut String) -> (String, String) {
    let prev = std::mem::replace(id, new_message_id());
    (prev, id.clone())
}

async fn send(tx: &mpsc::Sender<Result<AgentEvent, HarnessError>>, ev: AgentEvent) -> bool {
    tx.send(Ok(ev)).await.is_ok()
}

fn prompt_input(text: &str) -> Value {
    use zeron_proto::invocation::{Invocation, invocation_links, invocation_prompt};
    let mut input = vec![json!({"type": "text", "text": invocation_prompt(text)})];
    let mut seen = std::collections::HashSet::new();
    for (_, invocation) in invocation_links(text) {
        if let Invocation::Skill { name, path, .. } = invocation {
            if !zeron_proto::invocation::native_skill_identity(&path)
                && seen.insert((name.clone(), path.clone()))
            {
                input.push(json!({"type": "skill", "name": name, "path": path}));
            }
        }
    }
    Value::Array(input)
}

fn command_request(
    text: &str,
    thread_id: &str,
) -> Result<Option<(&'static str, Value)>, HarnessError> {
    let decoded = zeron_proto::invocation::invocation_prompt(text);
    let Some((name, args)) = zeron_proto::invocation::leading_command(&decoded) else {
        return Ok(None);
    };
    if matches!(name, "compact" | "review")
        && zeron_proto::invocation::invocation_links(text)
            .iter()
            .any(|(_, invocation)| {
                matches!(
                    invocation,
                    zeron_proto::invocation::Invocation::Skill { .. }
                )
            })
    {
        return Err(HarnessError::Protocol(
            "Codex commands cannot include skill selections; send them in a separate prompt".into(),
        ));
    }
    match name {
        "compact" if args.is_empty() => Ok(Some((
            "thread/compact/start",
            json!({"threadId": thread_id}),
        ))),
        "compact" => Err(HarnessError::Protocol(
            "/compact takes no arguments; send other text separately".into(),
        )),
        "review" => Ok(Some((
            "review/start",
            json!({
                "threadId": thread_id, "delivery": "inline",
                "target": if args.is_empty() { json!({"type":"uncommittedChanges"}) }
                    else { json!({"type":"custom", "instructions":args}) },
            }),
        ))),
        "model" | "permissions" | "approvals" | "new" | "clear" | "resume" | "fork" | "status"
        | "diff" | "mention" | "mcp" | "skills" | "plan" | "fast" | "logout" | "quit" | "exit"
        | "init" | "rename" | "feedback" | "ps" | "stop" | "clean" | "archive" | "delete" => {
            Err(HarnessError::Protocol(format!(
                "/{name} is not mapped in Helm's Codex integration. Available commands: /compact and /review."
            )))
        }
        _ => Ok(None),
    }
}

async fn start_turn(client: &RpcClient, params: Value) -> Result<String, HarnessError> {
    let text = params
        .pointer("/input/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let thread_id = params["threadId"].as_str().unwrap_or_default();
    let native = command_request(text, thread_id)?;
    if native.is_some()
        && params["input"]
            .as_array()
            .is_some_and(|input| input.len() > 1)
    {
        return Err(HarnessError::Protocol(
            "Codex commands cannot include skill selections; send them in a separate prompt".into(),
        ));
    }
    let (method, params) = native.unwrap_or(("turn/start", params));
    let started = client.request(method, params).await?;
    Ok(started["turn"]["id"].as_str().unwrap_or("").to_owned())
}

struct ThreadMode {
    model: String,
    effort: Option<String>,
    plan: bool,
}

async fn run_session(session: Session) {
    let Session {
        executable,
        title_only,
        idle,
        initialized,
        mut child,
        mut client,
        mut incoming,
        event_tx,
        controls,
        request,
        interrupt_grace,
        kill_grace,
        mut stderr_tail,
    } = session;
    let RunControls {
        realtime,
        execution_lease: _execution_lease,
        request_input,
        mut steering,
        interrupt,
        turn,
    } = controls;
    let request_input = Arc::new(request_input);

    let orchestrates = request.orchestrates();
    let (approval_policy, sandbox) = permissions(request.access, title_only || orchestrates);
    let reviewer = |live: &RunRequest| approvals_reviewer(live.access, title_only);
    let start_tier = service_tier(&request);

    let start_params = {
        let mut p = serde_json::Map::new();
        if title_only {
            p.insert("baseInstructions".into(), crate::TITLE_INSTRUCTIONS.into());
            p.insert(
                "developerInstructions".into(),
                crate::TITLE_INSTRUCTIONS.into(),
            );
            p.insert("ephemeral".into(), true.into());
            p.insert("config".into(), Value::Object(own_tools_off()));
        } else if request.orchestrates() {
            p.insert("config".into(), Value::Object(own_tools_off()));
        }
        p.insert("cwd".into(), Value::String(request.cwd.clone()));
        if let Some(instr) = request
            .system_instructions
            .as_deref()
            .filter(|_| !title_only)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            p.insert("developerInstructions".into(), Value::String(instr.to_owned()));
        }
        if let Some(mcp) = request.mcp.as_ref().filter(|_| !title_only) {
            let overrides = p
                .entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object");
            overrides.extend(codex_mcp_overrides(mcp));
        }
        if !title_only
            && (request.disable_native_subagents
                || request
                    .mcp
                    .as_ref()
                    .is_some_and(zeron_proto::McpServer::side_chats_only))
        {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .extend(agent_tools_off());
        }
        if !title_only && !request.extra_mcp.is_empty() {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .extend(codex_extra_mcp_overrides(&request.extra_mcp));
        }
        if !title_only && request.only_given_mcp() {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .insert("features.apps".into(), false.into());
        }
        if !title_only && request.code_mode {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .insert("features.code_mode".into(), true.into());
        }
        if !title_only && !orchestrates && request.access.is_read_only() {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .extend(beyond_reading_off());
        }
        if let Some(web_search) = bot_web_search(&request, title_only) {
            p.entry("config")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .expect("thread/start config overrides are an object")
                .insert("web_search".into(), web_search.into());
        }
        p.insert("approvalPolicy".into(), approval_policy.into());
        p.insert("sandbox".into(), sandbox_mode(sandbox).into());
        if let Some(reviewer) = reviewer(&request) {
            p.insert("approvalsReviewer".into(), reviewer.into());
        }
        if let Some(model) = &request.model {
            p.insert("model".into(), Value::String(model.clone()));
        }
        if let Some(tier) = &start_tier {
            p.insert("serviceTier".into(), Value::String(tier.clone()));
        }
        p
    };

    let mut attempt = 0;
    let mut opt_out = true;
    loop {
        if initialized {
            break;
        }
        let handshake = client.request("initialize", initialize_params(opt_out));
        let failed = tokio::select! {
            res = handshake => match res {
                Ok(_) => break,
                Err(e) => e,
            },
            _ = interrupt.cancelled() => {
                let _ = event_tx
                    .send(Ok(AgentEvent::Done {
                        status: DoneStatus::Interrupted,
                        result: None,
                        error: None,
                        session_id: None,
                    }))
                    .await;
                client.close_stdin_for_teardown();
                shutdown_child(&mut child, kill_grace).await;
                return;
            }
        };
        let exited = client.is_closed();
        if !exited && std::mem::take(&mut opt_out) {
            tracing::debug!(
                target: "zeron_harness::codex",
                "initialize refused ({failed}); retrying without notification opt-outs"
            );
            continue;
        }
        if exited && attempt < STARTUP_RETRY_DELAYS.len() {
            let status = child.try_wait().ok().flatten();
            tracing::warn!(
                target: "zeron_harness::codex",
                attempt = attempt + 1,
                error = %crate::crash_message("codex app-server", status, &stderr_tail),
                "app-server died before initialize; relaunching"
            );
            client.close_stdin_for_teardown();
            shutdown_child(&mut child, kill_grace).await;
            tokio::select! {
                _ = tokio::time::sleep(STARTUP_RETRY_DELAYS[attempt]) => {}
                _ = interrupt.cancelled() => {
                    let _ = event_tx
                        .send(Ok(AgentEvent::Done {
                            status: DoneStatus::Interrupted,
                            result: None,
                            error: None,
                            session_id: None,
                        }))
                        .await;
                    return;
                }
            }
            attempt += 1;
            match spawn_app_server(&executable, &request) {
                Ok(next) => {
                    child = next.child;
                    client = next.client;
                    incoming = next.incoming;
                    stderr_tail = next.stderr_tail;
                    continue;
                }
                Err(e) => {
                    let _ = event_tx
                        .send(Ok(AgentEvent::Done {
                            status: DoneStatus::Errored,
                            result: None,
                            error: Some(e.to_string()),
                            session_id: None,
                        }))
                        .await;
                    return;
                }
            }
        }
        let error = if exited {
            stderr_tail.wait_closed().await;
            format!(
                "initialize: {}",
                crate::crash_message(
                    "codex app-server",
                    child.try_wait().ok().flatten(),
                    &stderr_tail
                )
            )
        } else {
            failed.to_string()
        };
        let _ = event_tx
            .send(Ok(AgentEvent::Done {
                status: DoneStatus::Errored,
                result: None,
                error: Some(error),
                session_id: None,
            }))
            .await;
        client.close_stdin_for_teardown();
        shutdown_child(&mut child, kill_grace).await;
        return;
    }
    if !initialized {
        client.notify("initialized", None);
    }

    let setup = async {
        if realtime.is_some() {
            let _ = client
                .request("account/read", json!({"refreshToken": false}))
                .await;
        }

        let mut start_params = start_params.clone();
        if title_only || request.only_given_mcp() || orchestrates {
            let config = client
                .request(
                    "config/read",
                    json!({"includeLayers": false, "cwd": request.cwd}),
                )
                .await?;
            let zerons: HashSet<&str> = request
                .mcp
                .iter()
                .chain(&request.extra_mcp)
                .map(|server| server.name.as_str())
                .collect();
            if let Some(servers) = config["config"]["mcp_servers"].as_object() {
                let overrides = start_params
                    .entry("config")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .expect("thread/start config overrides are an object");
                for name in servers.keys().filter(|name| !zerons.contains(name.as_str())) {
                    overrides.insert(format!("mcp_servers.{name}.enabled"), false.into());
                }
            }
            if let Some(plugins) = plugin_mcp_servers_off(&client, &request.cwd).await {
                start_params
                    .entry("config")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .expect("thread/start config overrides are an object")
                    .insert("plugins".into(), plugins);
            }
        }
        let mut restore_notice = None;
        let thread = if let Some(resume) = &request.resume {
            let mut p = start_params.clone();
            p.insert("threadId".into(), Value::String(resume.clone()));
            match resume_thread(&client, Value::Object(p))
                .await
                .map_err(|e| (resume_unrecoverable(&e), e))
            {
                Ok(thread) => thread,
                Err((Some(reason), e)) => {
                    if command_request(&request.prompt, resume)?.is_some() {
                        return Err(e);
                    }
                    tracing::warn!(
                        target: "zeron_harness::codex",
                        "thread/resume failed (starting fresh): {e}"
                    );
                    restore_notice = Some(format!(
                        "Couldn't restore the earlier Codex conversation ({reason}), so this \
                         reply starts a new one without its context."
                    ));
                    client
                        .request("thread/start", Value::Object(start_params.clone()))
                        .await?
                }
                Err((None, e)) => return Err(e),
            }
        } else {
            client
                .request("thread/start", Value::Object(start_params.clone()))
                .await?
        };
        holds_to(&thread, approval_policy, sandbox)?;
        let thread_id = thread["thread"]["id"].as_str().unwrap_or("").to_owned();
        let mut children = subagents::Subagents::new(thread_id.clone());
        children.restore(&thread["thread"]);
        let voice_context = realtime::ThreadContext {
            cwd: thread["cwd"].as_str().unwrap_or(&request.cwd).to_owned(),
            model_provider: thread["modelProvider"].as_str().map(str::to_owned),
        };
        let thread_mode = ThreadMode {
            model: thread["model"].as_str().unwrap_or_default().to_owned(),
            effort: thread["reasoningEffort"].as_str().map(str::to_owned),
            plan: thread.pointer("/collaborationMode/mode") == Some(&json!("plan")),
        };
        Ok::<_, HarnessError>((thread_id, children, voice_context, restore_notice, thread_mode))
    };
    let (thread_id, mut children, voice_context, restore_notice, thread_mode) = tokio::select! {
        res = setup => match res {
            Ok(thread_id) => thread_id,
            Err(e) => {
                let error = setup_failure(e, &client, &mut child, &stderr_tail).await;
                let _ = event_tx
                    .send(Ok(AgentEvent::Done {
                        status: DoneStatus::Errored,
                        result: None,
                        error: Some(error),
                        session_id: None,
                    }))
                    .await;
                client.close_stdin_for_teardown();
                shutdown_child(&mut child, kill_grace).await;
                return;
            }
        },
        _ = interrupt.cancelled() => {
            let _ = event_tx
                .send(Ok(AgentEvent::Done {
                    status: DoneStatus::Interrupted,
                    result: None,
                    error: None,
                    session_id: None,
                }))
                .await;
            client.close_stdin_for_teardown();
            shutdown_child(&mut child, kill_grace).await;
            return;
        }
    };

    let mut live = request.clone();
    let mut names_mode = thread_mode.plan;
    let mut turn_params = |live: &RunRequest, text: &str| -> Value {
        let mut p = serde_json::Map::new();
        p.insert("threadId".into(), Value::String(thread_id.clone()));
        p.insert("input".into(), prompt_input(text));
        let (approval_policy, sandbox) = permissions(live.access, title_only || orchestrates);
        p.insert("approvalPolicy".into(), approval_policy.into());
        p.insert("sandboxPolicy".into(), sandbox_policy_value(sandbox));
        if let Some(reviewer) = reviewer(live) {
            p.insert("approvalsReviewer".into(), reviewer.into());
        }
        p.insert("summary".into(), "auto".into());
        if let Some(model) = &live.model {
            p.insert("model".into(), Value::String(model.clone()));
        }
        if let Some(effort) = to_effort(live.reasoning) {
            p.insert("effort".into(), effort.into());
        }
        if let Some(tier) = service_tier(live) {
            p.insert("serviceTier".into(), Value::String(tier));
        }
        names_mode |= live.plan;
        if names_mode {
            let model = live.model.as_deref().unwrap_or(&thread_mode.model);
            let effort = to_effort(live.reasoning).or(thread_mode.effort.as_deref());
            if model.is_empty() {
                tracing::warn!(
                    target: "zeron_harness::codex",
                    "no model to name the collaboration mode with; leaving it unchanged"
                );
            } else {
                p.insert(
                    "collaborationMode".into(),
                    collaboration_mode(live.plan, model, effort),
                );
            }
        }
        Value::Object(p)
    };

    let mut assistant_message_id = new_message_id();
    if !send(
        &event_tx,
        AgentEvent::SessionStarted {
            harness: HarnessId::Codex,
            model: request.model.clone().unwrap_or_default(),
            tools: Vec::new(),
            cwd: request.cwd.clone(),
            session_id: thread_id.clone(),
            assistant_message_id: assistant_message_id.clone(),
        },
    )
    .await
    {
        client.close_stdin_for_teardown();
        shutdown_child(&mut child, kill_grace).await;
        return;
    }
    if let Some(message) = restore_notice
        && !send(&event_tx, AgentEvent::Error { message }).await
    {
        client.close_stdin_for_teardown();
        shutdown_child(&mut child, kill_grace).await;
        return;
    }

    let mut router = TurnRouter::default();
    let _voice_bridge = realtime.map(|controls| {
        realtime::attach(
            client.clone(),
            thread_id.clone(),
            executable,
            voice_context,
            controls,
        )
    });
    if !idle {
        match start_turn(&client, turn_params(&live, &request.prompt)).await {
            Ok(id) => router.adopt_started(id),
            Err(e) => {
                let error = setup_failure(e, &client, &mut child, &stderr_tail).await;
                let _ = event_tx
                    .send(Ok(AgentEvent::Done {
                        status: DoneStatus::Errored,
                        result: None,
                        error: Some(error),
                        session_id: Some(thread_id.clone()),
                    }))
                    .await;
                client.close_stdin_for_teardown();
                shutdown_child(&mut child, kill_grace).await;
                return;
            }
        }
    }

    let mut streamed_text: HashSet<String> = HashSet::new();
    let mut reasoning_streams: HashMap<String, ReasoningStream> = HashMap::new();
    let mut pending_usage: Option<AgentEvent> = None;
    let mut held_error: Option<String> = None;
    let mut rate_limits: Option<Value> = None;
    let request_slots = Arc::new(tokio::sync::Semaphore::new(MAX_PENDING_SERVER_REQUESTS));
    let mut prune_query: Option<tokio::sync::oneshot::Receiver<(String, Option<HashSet<String>>)>> =
        None;
    let mut queued_steers: VecDeque<(String, Option<Box<RunRequest>>)> = VecDeque::new();
    let mut accepted_steers: VecDeque<String> = VecDeque::new();
    let mut stop_when_announced = false;
    let mut open_commands: HashMap<String, OpenCommand> = HashMap::new();
    let mut prune_at: Option<(tokio::time::Instant, String)> = None;
    let mut pruning: Option<String> = None;
    let mut steering_open = true;
    let mut interrupted = false;
    let mut interrupt_sent = false;
    let mut stopping = false;
    let mut done_current = idle;
    let mut current_native = command_request(&request.prompt, &thread_id)
        .ok()
        .flatten()
        .is_some();
    let mut done_after_interrupt = false;
    let mut escalation: Option<tokio::task::JoinHandle<()>> = None;
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut torn_down: Vec<crate::process::Tracked> = Vec::new();

    let mut recovery = recovery::Recovery::new(turn.resume_path.clone());
    'main: loop {
        tokio::select! {
            inc = incoming.recv() => match inc {
                Some(Incoming::Notification { method, params }) => {
                if method == "error" && request_slots.available_permits() != MAX_PENDING_SERVER_REQUESTS {
                    recovery.progress();
                } else {
                    recovery.notification(&method, &params, &thread_id);
                }
                if let Some(nthread) = notification_thread_id(&method, &params)
                    && !nthread.is_empty()
                    && nthread != thread_id
                {
                    match route_child_notification(&method) {
                        ChildRoute::Parent => {
                        }
                        ChildRoute::Consumed => continue,
                        ChildRoute::Subagent => {
                            for event in children.notification(&nthread, &method, &params) {
                                if !send(&event_tx, event).await {
                                    break 'main;
                                }
                            }
                            continue;
                        }
                    }
                }
                match method.as_str() {
                    "turn/started" => {
                        let id = turn_id(&params);
                        if done_current && !id.is_empty() && !router.is_completed(&id) {
                            done_current = false;
                            let (prev, next) = rotate(&mut assistant_message_id);
                            if !send(&event_tx, AgentEvent::Steered {
                                assistant_message_id: Some(prev),
                                next_assistant_message_id: Some(next),
                            }).await {
                                break 'main;
                            }
                        }
                        router.note_started(id);
                        if let Some(id) = router.active.as_deref() {
                            recovery.started(id);
                        }
                        if std::mem::take(&mut stop_when_announced)
                            && let Some(active) = router.active.clone()
                        {
                            send_turn_interrupt(&client, &thread_id, active);
                        }
                    }

                    "item/autoApprovalReview/started" | "item/autoApprovalReview/completed" => {
                        if let Some(event) = normalize::auto_review_event(&params)
                            && !send(&event_tx, event).await
                        {
                            break 'main;
                        }
                    }

                    "item/commandExecution/outputDelta" => {
                        if let (Some(id), Some(delta)) = (
                            params.get("itemId").and_then(Value::as_str),
                            params.get("delta").and_then(Value::as_str),
                        ) && open_commands.contains_key(id)
                        {
                            turn.append_background_output(id, delta);
                        }
                    }

                    "item/agentMessage/delta" => {
                        streamed_text.insert(item_id(&params));
                        if let Some(text) = delta_text(&params)
                            && !send(&event_tx, AgentEvent::TextDelta { text }).await
                        {
                            break 'main;
                        }
                    }

                    "item/reasoning/textDelta" | "item/reasoning/summaryTextDelta"
                    | "item/reasoning/summaryPartAdded" => {
                        for event in reasoning_streams.entry(thread_id.clone()).or_default()
                            .map(&method, &params)
                        {
                            if !send(&event_tx, event).await {
                                break 'main;
                            }
                        }
                    }

                    "item/started" | "item/completed" => {
                        let phase = if method == "item/started" {
                            Phase::Started
                        } else {
                            Phase::Completed
                        };
                        let item = params.get("item").unwrap_or(&Value::Null);
                        if matches!(item_type(item), "commandExecution" | "command_execution") {
                            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                            let changed = if phase == Phase::Started {
                                let command = OpenCommand {
                                    process: item.get("processId").and_then(Value::as_str).map(str::to_owned),
                                    turn: router.active.clone(),
                                    command: shown_command(
                                        item.get("command").and_then(Value::as_str).unwrap_or_default(),
                                    ),
                                    since: chrono::Utc::now(),
                                };
                                open_commands.insert(id.to_owned(), command).is_none()
                            } else {
                                turn.clear_background_output(id);
                                open_commands.remove(id).is_some()
                            };
                            if changed {
                                turn.set_background(open_commands.len());
                                publish_background(&turn, &open_commands, router.active.as_deref(), pruning.as_deref());
                            }
                        }
                        if matches!(item_type(item), "userMessage" | "user_message")
                            && let Some(at) = item
                                .get("clientId")
                                .and_then(Value::as_str)
                                .and_then(|id| accepted_steers.iter().position(|s| s == id))
                        {
                            for _ in 0..=at {
                                accepted_steers.pop_front();
                                let (prev, next) = rotate(&mut assistant_message_id);
                                if !send(&event_tx, AgentEvent::Steered {
                                    assistant_message_id: Some(prev),
                                    next_assistant_message_id: Some(next),
                                }).await {
                                    break 'main;
                                }
                            }
                        }
                        if phase == Phase::Completed {
                            let output = match item_type(item) {
                                "exitedReviewMode" => {
                                    item.get("review").and_then(Value::as_str).map(str::to_owned)
                                }
                                "contextCompaction" => Some("Context compacted.".to_owned()),
                                "plan" => item.get("text").and_then(Value::as_str)
                                    .filter(|text| !text.trim().is_empty())
                                    .map(|text| format!("{}\n\n", text.trim_end())),
                                _ => None,
                            };
                            if let Some(text) = output
                                && !send(&event_tx, AgentEvent::TextDelta { text }).await
                            { break 'main; }
                        }
                        if matches!(item_type(item), "agentMessage" | "agent_message") {
                            if phase == Phase::Completed {
                                let id = item.get("id").and_then(Value::as_str).unwrap_or("");
                                let text = item.get("text").and_then(Value::as_str).unwrap_or("");
                                if !streamed_text.contains(id)
                                    && !text.is_empty()
                                    && !send(&event_tx, AgentEvent::TextDelta { text: text.into() }).await
                                {
                                    break 'main;
                                }
                                if !send(
                                    &event_tx,
                                    AgentEvent::TextDelta {
                                        text: "\n\n".into(),
                                    },
                                )
                                .await
                                {
                                    break 'main;
                                }
                                let (prev, _next) = rotate(&mut assistant_message_id);
                                if !send(
                                    &event_tx,
                                    AgentEvent::AssistantMessageCompleted {
                                        assistant_message_id: prev,
                                    },
                                )
                                .await
                                {
                                    break 'main;
                                }
                            }
                        } else {
                            for ev in children.parent_item(phase, item) {
                                if !send(&event_tx, ev).await {
                                    break 'main;
                                }
                            }
                        }
                    }

                    "thread/tokenUsage/updated" => {
                        if let Some(usage) = normalize::context_usage_event(&params)
                            && !send(&event_tx, usage).await { break 'main; }
                        if let Some(usage) = usage_event(&params) {
                            pending_usage = Some(usage);
                        }
                    }

                    "turn/plan/updated" => {
                        for ev in normalize::plan_update_events(&params) {
                            if !send(&event_tx, ev).await { break 'main; }
                        }
                    }

                    "turn/completed" => {
                        let id = turn_id(&params);
                        if !router.settles(&id) {
                            tracing::debug!(
                                target: "zeron_harness::codex",
                                turn = %id,
                                "stale turn/completed ignored (not the turn in flight)"
                            );
                            router.note_completed(&id);
                            continue 'main;
                        }
                        router.note_completed(&id);
                        stop_when_announced = false;
                        let interrupted_turn = interrupted
                            || stopping
                            || params.pointer("/turn/status").and_then(Value::as_str) == Some("interrupted");
                        if interrupted_turn {
                            pruning = Some(id.clone());
                        }
                        publish_background(&turn, &open_commands, router.active.as_deref(), pruning.as_deref());
                        while accepted_steers.pop_front().is_some() {
                            let (prev, next) = rotate(&mut assistant_message_id);
                            if !send(&event_tx, AgentEvent::Steered {
                                assistant_message_id: Some(prev),
                                next_assistant_message_id: Some(next),
                            }).await {
                                break 'main;
                            }
                        }
                        streamed_text.clear();
                        if let Some(usage) = pending_usage.take()
                            && !send(&event_tx, usage).await
                        {
                            break 'main;
                        }
                        let (error, notice) =
                            settle_turn_error(&params, held_error.take(), rate_limits.as_ref());
                        let status = if interrupted || stopping {
                            DoneStatus::Interrupted
                        } else if error.is_some() {
                            DoneStatus::Errored
                        } else if params.pointer("/turn/status").and_then(Value::as_str)
                            == Some("interrupted")
                        {
                            DoneStatus::Interrupted
                        } else {
                            DoneStatus::Completed
                        };
                        if status == DoneStatus::Interrupted {
                            prune_at = Some((tokio::time::Instant::now() + COMMAND_EXIT_GRACE, id.clone()));
                        }
                        if let Some(message) = notice.filter(|_| status == DoneStatus::Completed)
                            && !send(&event_tx, AgentEvent::Error { message }).await
                        {
                            break 'main;
                        }
                        stopping = false;
                        done_current = true;
                        if !send(
                            &event_tx,
                            AgentEvent::Done {
                                status,
                                result: None,
                                error,
                                session_id: Some(thread_id.clone()),
                            },
                        )
                        .await
                        {
                            break 'main;
                        }
                        if interrupted {
                            done_after_interrupt = true;
                            break 'main;
                        }
                        current_native = false;
                        if let Some((text, config)) = queued_steers.pop_front() {
                            if let Some(next) = config {
                                live = *next;
                            }
                            current_native = command_request(&text, &thread_id).ok().flatten().is_some();
                            if !steer_as_new_turn(
                                &client,
                                turn_params(&live, &text),
                                &mut router,
                                &event_tx,
                                &mut assistant_message_id,
                                &mut done_current,
                            )
                            .await
                            {
                                break 'main;
                            }
                        } else if !steering_open {
                            break 'main;
                        }
                    }

                    "turn/failed" => {
                        let id = turn_id(&params);
                        if !router.settles(&id) {
                            router.note_completed(&id);
                            continue 'main;
                        }
                        router.note_completed(&id);
                        stop_when_announced = false;
                        accepted_steers.clear();
                        let held = held_error.take();
                        if let Some(usage) = pending_usage.take()
                            && !send(&event_tx, usage).await
                        {
                            break 'main;
                        }
                        done_current = true;
                        if std::mem::take(&mut stopping) && !interrupted {
                            if !send(&event_tx, AgentEvent::Done {
                                status: DoneStatus::Interrupted,
                                result: None,
                                error: None,
                                session_id: Some(thread_id.clone()),
                            }).await {
                                break 'main;
                            }
                            continue 'main;
                        }
                        if interrupted {
                            done_after_interrupt = true;
                        }
                        let _ = send(
                            &event_tx,
                            AgentEvent::Done {
                                status: if interrupted {
                                    DoneStatus::Interrupted
                                } else {
                                    DoneStatus::Errored
                                },
                                result: None,
                                error: Some(
                                    turn_error_message(&params, rate_limits.as_ref())
                                        .or(held)
                                        .unwrap_or_else(|| "Codex turn failed".into()),
                                ),
                                session_id: Some(thread_id.clone()),
                            },
                        )
                        .await;
                        break 'main;
                    }

                    "turn/aborted" => {
                        let id = turn_id(&params);
                        if !router.settles(&id) {
                            router.note_completed(&id);
                            continue 'main;
                        }
                        router.note_completed(&id);
                        stop_when_announced = false;
                        accepted_steers.clear();
                        held_error = None;
                        done_current = true;
                        prune_at = Some((tokio::time::Instant::now() + COMMAND_EXIT_GRACE, id.clone()));
                        pruning = Some(id.clone());
                        publish_background(&turn, &open_commands, router.active.as_deref(), pruning.as_deref());
                        if std::mem::take(&mut stopping) && !interrupted {
                            if !send(&event_tx, AgentEvent::Done {
                                status: DoneStatus::Interrupted,
                                result: None,
                                error: None,
                                session_id: Some(thread_id.clone()),
                            }).await {
                                break 'main;
                            }
                            continue 'main;
                        }
                        if interrupted {
                            done_after_interrupt = true;
                        }
                        let _ = send(
                            &event_tx,
                            AgentEvent::Done {
                                status: DoneStatus::Interrupted,
                                result: None,
                                error: None,
                                session_id: Some(thread_id.clone()),
                            },
                        )
                        .await;
                        break 'main;
                    }

                    "error" => {
                        let notice = normalize::error_notice(&params, rate_limits.as_ref());
                        if notice.will_retry {
                            tracing::info!(
                                target: "zeron_harness::codex",
                                "codex retrying: {}", notice.message
                            );
                        } else if !done_current {
                            held_error = Some(notice.message);
                        } else if !send(&event_tx, AgentEvent::Error { message: notice.message }).await {
                            break 'main;
                        }
                    }

                    "account/rateLimits/updated" => {
                        normalize::merge_rate_limits(&mut rate_limits, &params);
                    }

                    _ => {}
                }
                }

                Some(Incoming::Request { id, method, params }) => {
                    recovery.progress();
                    handle_server_request(
                        &client,
                        id,
                        &method,
                        &params,
                        live.access,
                        (live.access == AccessMode::Supervised && live.is_bot_run())
                            .then_some(Path::new(&live.cwd)),
                        &request_input,
                        &request_slots,
                    );
                }

                Some(Incoming::ResponseBarrier { .. }) => {}
                Some(Incoming::Eof) | None => break 'main,
            },

            action = recovery.ready(), if recovery.pending() => {
                if done_current || current_native || stopping || interrupted
                    || !router.announced || interrupt.is_cancelled() || turn.stop_pending()
                    || !incoming.is_empty() || !steering.is_empty() || !queued_steers.is_empty()
                    || !accepted_steers.is_empty() || !open_commands.is_empty()
                    || request_slots.available_permits() != MAX_PENDING_SERVER_REQUESTS
                    || event_tx.is_closed()
                {
                    recovery.progress();
                } else if let Some(params) = recovery.act(
                    action, &thread_id, router.active.as_deref(), &request_input,
                ) {
                    // This action expires with the turn. Never pass it through the
                    // regular steer path, which retries rejected input as a new turn.
                    let response = client.request_now("turn/steer", params);
                    tokio::spawn(async move {
                        if let Err(e) = response.await {
                            tracing::debug!(target: "zeron_harness::codex", "wake steer rejected: {e}");
                        }
                    });
                }
            },

            steer = steering.recv(), if steering_open && !interrupted => match steer {
                Some(msg) => {
                    recovery.progress();
                    let text = msg.prompt;
                    if !done_current
                        && (!queued_steers.is_empty()
                            || current_native
                            || msg.config.is_some()
                            || !matches!(command_request(&text, &thread_id), Ok(None)))
                    {
                        queued_steers.push_back((text, msg.config));
                        continue 'main;
                    }
                    if let Some(next) = msg.config {
                        live = *next;
                    }
                    if let Some(expected) = router.active.clone() {
                        let client_id = new_message_id();
                        let steer_params = json!({
                            "threadId": thread_id,
                            "expectedTurnId": expected,
                            "clientUserMessageId": client_id,
                            "input": prompt_input(&text),
                        });
                        match client.request("turn/steer", steer_params).await {
                            Ok(_) => accepted_steers.push_back(client_id),
                            Err(e) => {
                                tracing::debug!(
                                    target: "zeron_harness::codex",
                                    "turn/steer rejected (queued as next turn): {e}"
                                );
                                if router.active.as_deref() == Some(expected.as_str())
                                    && !router.is_completed(&expected)
                                {
                                    queued_steers.push_back((text, None));
                                } else {
                                    current_native = command_request(&text, &thread_id).ok().flatten().is_some();
                                    if !steer_as_new_turn(
                                        &client, turn_params(&live, &text), &mut router, &event_tx,
                                        &mut assistant_message_id, &mut done_current,
                                    ).await { break 'main; }
                                }
                            }
                        }
                    } else {
                        current_native = command_request(&text, &thread_id).ok().flatten().is_some();
                        if !steer_as_new_turn(
                            &client, turn_params(&live, &text), &mut router, &event_tx,
                            &mut assistant_message_id, &mut done_current,
                        ).await { break 'main; }
                    }
                }
                None => {
                    steering_open = false;
                    if done_current && router.active.is_none() && queued_steers.is_empty() {
                        break 'main;
                    }
                }
            },

            _ = turn.stop_requested(), if !interrupted => {
                recovery.progress();
                queued_steers.clear();
                match router.active.clone() {
                    Some(active) if !done_current => {
                        stopping = true;
                        if router.announced {
                            send_turn_interrupt(&client, &thread_id, active);
                        } else {
                            stop_when_announced = true;
                        }
                    }
                    _ => {
                        done_current = true;
                        if !send(&event_tx, AgentEvent::Done {
                            status: DoneStatus::Interrupted,
                            result: None,
                            error: None,
                            session_id: Some(thread_id.clone()),
                        }).await {
                            break 'main;
                        }
                    }
                }
            },

            item = turn.background_stop_requested(), if !interrupted => {
                if let Some(open) = open_commands.get(&item) {
                    let Some(process) = open.process.clone() else {
                        tracing::debug!(target: "zeron_harness::codex", item = %item, "no process id to terminate");
                        continue 'main;
                    };
                    let client = client.clone();
                    let thread = thread_id.clone();
                    tokio::spawn(async move {
                        let params = json!({ "threadId": thread, "processId": process });
                        if let Err(e) = client.request("thread/backgroundTerminals/terminate", params).await {
                            tracing::debug!(target: "zeron_harness::codex", "terminate failed: {e}");
                        }
                    });
                    if prune_at.is_none() && prune_query.is_none()
                        && let Some(started_in) = open.turn.clone()
                    {
                        prune_at = Some((tokio::time::Instant::now() + COMMAND_EXIT_GRACE, started_in));
                    }
                }
            },

            _ = interrupt.cancelled(), if !interrupt_sent => {
                recovery.progress();
                interrupt_sent = true;
                interrupted = true;
                #[cfg(unix)]
                if let Some(pid) = child.id() {
                    torn_down = crate::process::descendants(pid).await;
                }
                if let Some(turn) = router.active.clone() {
                    let client = client.clone();
                    let thread = thread_id.clone();
                    tokio::spawn(async move {
                        if let Err(e) = client
                            .request("turn/interrupt", json!({ "threadId": thread, "turnId": turn }))
                            .await
                        {
                            tracing::debug!(
                                target: "zeron_harness::codex",
                                "turn/interrupt failed (escalation will reap): {e}"
                            );
                        }
                    });
                    if let Some(pid) = crate::process::signal_target(&child) {
                        escalation = Some(tokio::spawn(async move {
                            tokio::time::sleep(interrupt_grace).await;
                            send_signal(&pid, Signal::Term);
                            tokio::time::sleep(kill_grace).await;
                            send_signal(&pid, Signal::Kill);
                        }));
                    }
                } else {
                    break 'main;
                }
            },

            _ = tokio::time::sleep_until(
                prune_at.as_ref().map_or_else(tokio::time::Instant::now, |(at, _)| *at)
            ), if prune_at.is_some() => {
                let (_, stopped) = prune_at.take().expect("guarded by if");
                let (tx, rx) = tokio::sync::oneshot::channel();
                let client = client.clone();
                let thread = thread_id.clone();
                tokio::spawn(async move {
                    let _ = tx.send((stopped, background_terminals(&client, &thread).await));
                });
                prune_query = Some(rx);
            },

            answer = async { prune_query.as_mut().expect("guarded by if").await }, if prune_query.is_some() => {
                prune_query = None;
                if let Ok((stopped, live)) = answer {
                    open_commands.retain(|item, open| {
                        let keep = open.turn.as_deref() != Some(stopped.as_str())
                            || match &live {
                                Some(live) => {
                                    live.contains(item.as_str())
                                        || open.process.as_deref().is_some_and(|pid| live.contains(pid))
                                }
                                None => open.process.as_deref().is_some_and(process_alive),
                            };
                        if !keep {
                            turn.clear_background_output(item);
                        }
                        keep
                    });
                    turn.set_background(open_commands.len());
                    if pruning.as_deref() == Some(stopped.as_str()) {
                        pruning = None;
                    }
                    publish_background(&turn, &open_commands, router.active.as_deref(), pruning.as_deref());
                }
            },

            _ = event_tx.closed() => break 'main,
        }
    }

    if !event_tx.is_closed() {
        if interrupted && !done_after_interrupt {
            let _ = event_tx
                .send(Ok(AgentEvent::Done {
                    status: DoneStatus::Interrupted,
                    result: None,
                    error: None,
                    session_id: Some(thread_id.clone()),
                }))
                .await;
        } else if !interrupted && !done_current {
            let crash = crash_report(&mut child, &stderr_tail).await;
            let error = match held_error.take() {
                Some(held) => format!("{held}\n\n{crash}"),
                None => crash,
            };
            let _ = event_tx
                .send(Ok(AgentEvent::Done {
                    status: DoneStatus::Errored,
                    result: None,
                    error: Some(error),
                    session_id: Some(thread_id.clone()),
                }))
                .await;
        }
    }

    client.close_stdin_for_teardown();
    crate::shutdown_agent(&mut child, torn_down, kill_grace).await;
    if let Some(handle) = escalation {
        handle.abort();
    }
}

const COMMAND_EXIT_GRACE: Duration = Duration::from_secs(3);

struct OpenCommand {
    process: Option<String>,
    turn: Option<String>,
    command: String,
    since: chrono::DateTime<chrono::Utc>,
}

fn publish_background(
    turn: &crate::TurnControl,
    open: &HashMap<String, OpenCommand>,
    active: Option<&str>,
    pruning: Option<&str>,
) {
    let mut listed: Vec<_> = open
        .iter()
        .filter(|(_, c)| {
            c.turn
                .as_deref()
                .is_none_or(|t| Some(t) != active && Some(t) != pruning)
        })
        .map(|(id, c)| zeron_proto::BackgroundTask {
            id: id.clone(),
            command: c.command.clone(),
            description: None,
            started_at: c.since,
        })
        .collect();
    listed.sort_by(|a, b| {
        a.started_at
            .cmp(&b.started_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    turn.set_background_processes(listed);
}

fn shown_command(command: &str) -> String {
    let command = command.trim();
    let Some((shell, rest)) = command
        .split_once(" -lc ")
        .or_else(|| command.split_once(" -c "))
    else {
        return command.to_owned();
    };
    let shell = shell.rsplit(['/', '\\']).next().unwrap_or(shell);
    if !matches!(shell, "bash" | "zsh" | "sh" | "fish" | "dash") {
        return command.to_owned();
    }
    let rest = rest.trim();
    match rest.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        Some(inner) => inner.replace("'\\''", "'"),
        None => rest
            .strip_prefix('"')
            .and_then(|r| r.strip_suffix('"'))
            .unwrap_or(rest)
            .to_owned(),
    }
}

const MAX_PENDING_SERVER_REQUESTS: usize = 32;

async fn background_terminals(client: &RpcClient, thread: &str) -> Option<HashSet<String>> {
    let mut live = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..100 {
        let mut params = json!({ "threadId": thread });
        if let Some(cursor) = &cursor {
            params["cursor"] = cursor.clone().into();
        }
        let page = match tokio::time::timeout(
            Duration::from_secs(5),
            client.request("thread/backgroundTerminals/list", params),
        )
        .await
        {
            Ok(Ok(page)) => page,
            Ok(Err(e)) => {
                tracing::debug!(target: "zeron_harness::codex", "background terminals unavailable: {e}");
                return None;
            }
            Err(_) => return None,
        };
        for terminal in page["data"].as_array().into_iter().flatten() {
            for key in ["processId", "itemId"] {
                if let Some(id) = terminal[key].as_str().filter(|id| !id.is_empty()) {
                    live.insert(id.to_owned());
                }
            }
        }
        match page["nextCursor"].as_str().filter(|next| !next.is_empty()) {
            Some(next) if cursor.as_deref() != Some(next) => cursor = Some(next.to_owned()),
            _ => return Some(live),
        }
    }
    Some(live)
}

fn process_alive(pid: &str) -> bool {
    #[cfg(unix)]
    {
        pid.parse::<i32>()
            .is_ok_and(|pid| pid > 0 && unsafe { libc::kill(pid, 0) } == 0)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let Ok(pid) = pid.parse::<u32>() else {
            return false;
        };
        if pid == 0 {
            return false;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut code = 0u32;
            let alive = GetExitCodeProcess(handle, &mut code) != 0 && code == STILL_ACTIVE as u32;
            CloseHandle(handle);
            alive
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn send_turn_interrupt(client: &RpcClient, thread_id: &str, turn: String) {
    let client = client.clone();
    let thread = thread_id.to_owned();
    tokio::spawn(async move {
        if let Err(e) = client
            .request(
                "turn/interrupt",
                json!({ "threadId": thread, "turnId": turn }),
            )
            .await
        {
            tracing::warn!(target: "zeron_harness::codex", "turn/interrupt failed: {e}");
        }
    });
}

async fn steer_as_new_turn(
    client: &RpcClient,
    params: Value,
    router: &mut TurnRouter,
    event_tx: &mpsc::Sender<Result<AgentEvent, HarnessError>>,
    assistant_message_id: &mut String,
    done_current: &mut bool,
) -> bool {
    match start_turn(client, params).await {
        Ok(id) => {
            router.adopt_started(id);
            *done_current = false;
            let (prev, next) = rotate(assistant_message_id);
            send(
                event_tx,
                AgentEvent::Steered {
                    assistant_message_id: Some(prev),
                    next_assistant_message_id: Some(next),
                },
            )
            .await
        }
        Err(e) => {
            let _ = send(
                event_tx,
                AgentEvent::Error {
                    message: format!("Steering failed: {e}"),
                },
            )
            .await;
            false
        }
    }
}

type RequestInputFn = Box<
    dyn Fn(Vec<UserInputQuestion>) -> tokio::sync::oneshot::Receiver<Vec<UserInputAnswer>>
        + Send
        + Sync,
>;

fn approval_action(method: &str) -> crate::approval::Action {
    if method == "item/fileChange/requestApproval" {
        crate::approval::Action::Edit
    } else {
        crate::approval::Action::Other
    }
}

fn literal_command_words(command: &str) -> Option<Vec<String>> {
    if command.is_empty() || command.len() > 4096 {
        return None;
    }
    const UNQUOTED: &str = "_-./:@%+=,";
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for ch in command.chars() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else if ch.is_control() {
                    return None;
                } else {
                    word.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if matches!(ch, '$' | '`' | '\\') || ch.is_control() {
                    return None;
                } else {
                    word.push(ch);
                }
            }
            _ => match ch {
                '\'' | '"' => {
                    in_word = true;
                    quote = Some(ch);
                }
                ' ' | '\t' => {
                    if in_word {
                        words.push(std::mem::take(&mut word));
                        in_word = false;
                    }
                }
                c if c.is_ascii_alphanumeric() || UNQUOTED.contains(c) => {
                    in_word = true;
                    word.push(c);
                }
                _ => return None,
            },
        }
    }
    if quote.is_some() {
        return None;
    }
    if in_word {
        words.push(word);
    }
    (!words.is_empty()).then_some(words)
}

fn sed_print_script(script: &str) -> bool {
    script.contains('p')
        && script
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '$' | ',' | ';' | 'p' | ' ' | '\t'))
}

fn sed_print_files(args: &[String]) -> Option<Vec<String>> {
    let mut quiet = false;
    let mut expressions = 0usize;
    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        if !arg.starts_with('-') || arg == "-" {
            break;
        }
        match arg.as_str() {
            "--" => {
                i += 1;
                break;
            }
            "-n" | "--quiet" | "--silent" => {
                quiet = true;
                i += 1;
            }
            "-E" | "-r" | "-s" | "-u" | "--regexp-extended" | "--separate" | "--unbuffered" => {
                i += 1;
            }
            "-e" | "--expression" => {
                let Some(expression) = args.get(i + 1) else {
                    return None;
                };
                if !sed_print_script(expression) {
                    return None;
                }
                expressions += 1;
                i += 2;
            }
            _ if !arg.starts_with("--")
                && arg.len() > 1
                && arg[1..].chars().all(|c| "nErsu".contains(c)) =>
            {
                quiet |= arg.contains('n');
                i += 1;
            }
            _ => return None,
        }
    }
    if expressions == 0 {
        let Some(script) = args.get(i) else {
            return None;
        };
        if !sed_print_script(script) {
            return None;
        }
        expressions = 1;
        i += 1;
    }
    let files = &args[i..];
    (quiet
        && expressions > 0
        && !files.is_empty()
        && files.iter().all(|file| !file.is_empty() && !file.starts_with('-')))
        .then(|| files.to_vec())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptValue {
    Flag,
    OptBool,
    Count,
    NonNegative,
    NonEmpty,
    AttachedNonEmpty,
    GhState,
}

#[derive(Clone, Copy)]
struct OptSpec {
    long: Option<&'static str>,
    short: Option<char>,
    value: OptValue,
}

const fn flag(long: &'static str, short: Option<char>) -> OptSpec {
    OptSpec { long: Some(long), short, value: OptValue::Flag }
}

const fn short_flag(short: char) -> OptSpec {
    OptSpec { long: None, short: Some(short), value: OptValue::Flag }
}

const fn value(long: &'static str, short: Option<char>, value: OptValue) -> OptSpec {
    OptSpec { long: Some(long), short, value }
}

const CAT_OPTS: &[OptSpec] = &[
    flag("--number", Some('n')),
    flag("--number-nonblank", Some('b')),
    flag("--show-ends", Some('E')),
    flag("--show-tabs", Some('T')),
    flag("--show-nonprinting", Some('v')),
    flag("--squeeze-blank", Some('s')),
    flag("--show-all", Some('A')),
    short_flag('e'),
    short_flag('t'),
];

const HEAD_OPTS: &[OptSpec] = &[
    value("--lines", Some('n'), OptValue::Count),
    value("--bytes", Some('c'), OptValue::Count),
    flag("--quiet", Some('q')),
    flag("--silent", None),
    flag("--verbose", Some('v')),
    flag("--zero-terminated", Some('z')),
];

const TAIL_OPTS: &[OptSpec] = &[
    value("--lines", Some('n'), OptValue::Count),
    value("--bytes", Some('c'), OptValue::Count),
    flag("--quiet", Some('q')),
    flag("--silent", None),
    flag("--verbose", Some('v')),
    flag("--zero-terminated", Some('z')),
];

const LS_OPTS: &[OptSpec] = &[
    flag("--long", Some('l')),
    flag("--human-readable", Some('h')),
    flag("--all", Some('a')),
    flag("--almost-all", Some('A')),
    flag("--directory", Some('d')),
    short_flag('1'),
];

const WC_OPTS: &[OptSpec] = &[
    flag("--lines", Some('l')),
    flag("--words", Some('w')),
    flag("--bytes", Some('c')),
    flag("--chars", Some('m')),
    flag("--max-line-length", Some('L')),
];

const GREP_OPTS: &[OptSpec] = &[
    flag("--extended-regexp", Some('E')),
    flag("--fixed-strings", Some('F')),
    flag("--ignore-case", Some('i')),
    flag("--invert-match", Some('v')),
    flag("--word-regexp", Some('w')),
    flag("--line-regexp", Some('x')),
    flag("--line-number", Some('n')),
    flag("--count", Some('c')),
    flag("--files-with-matches", Some('l')),
    flag("--files-without-match", Some('L')),
    flag("--no-filename", Some('h')),
    flag("--with-filename", Some('H')),
    flag("--no-messages", Some('s')),
    flag("--quiet", Some('q')),
    flag("--silent", None),
];

const RG_OPTS: &[OptSpec] = &[
    flag("--line-number", Some('n')),
    flag("--no-line-number", Some('N')),
    flag("--ignore-case", Some('i')),
    flag("--case-sensitive", Some('s')),
    flag("--smart-case", Some('S')),
    flag("--fixed-strings", Some('F')),
    flag("--word-regexp", Some('w')),
    flag("--line-regexp", Some('x')),
    flag("--invert-match", Some('v')),
    flag("--count", Some('c')),
    flag("--count-matches", None),
    flag("--files-with-matches", Some('l')),
    flag("--files-without-match", None),
    flag("--only-matching", Some('o')),
    flag("--quiet", Some('q')),
    flag("--with-filename", Some('H')),
    flag("--no-filename", Some('I')),
    flag("--no-heading", None),
    flag("--heading", None),
    flag("--column", None),
    flag("--byte-offset", Some('b')),
    flag("--trim", None),
    flag("--no-messages", None),
    flag("--stats", None),
    flag("--json", None),
    flag("--vimgrep", None),
    flag("--null", Some('0')),
    flag("--null-data", None),
    value("--max-count", Some('m'), OptValue::NonNegative),
    value("--after-context", Some('A'), OptValue::NonNegative),
    value("--before-context", Some('B'), OptValue::NonNegative),
    value("--context", Some('C'), OptValue::NonNegative),
];

const GIT_LOG_OPTS: &[OptSpec] = &[
    flag("--oneline", None),
    flag("--no-merges", None),
    flag("--merges", None),
    flag("--first-parent", None),
    flag("--all", None),
    flag("--branches", None),
    flag("--tags", None),
    flag("--remotes", None),
    flag("--stat", None),
    flag("--shortstat", None),
    flag("--numstat", None),
    flag("--name-only", None),
    flag("--name-status", None),
    flag("--graph", None),
    flag("--reverse", None),
    flag("--topo-order", None),
    flag("--date-order", None),
    flag("--author-date-order", None),
    flag("--abbrev-commit", None),
    flag("--no-abbrev-commit", None),
    flag("--decorate", None),
    flag("--no-decorate", None),
    flag("--no-patch", None),
    flag("--no-color", None),
    value("--max-count", Some('n'), OptValue::Count),
    value("--skip", None, OptValue::NonNegative),
    value("--since", None, OptValue::NonEmpty),
    value("--until", None, OptValue::NonEmpty),
    value("--author", None, OptValue::NonEmpty),
    value("--grep", None, OptValue::NonEmpty),
    value("--format", None, OptValue::AttachedNonEmpty),
    value("--pretty", None, OptValue::AttachedNonEmpty),
    value("--date", None, OptValue::NonEmpty),
];

const GH_PR_LIST_OPTS: &[OptSpec] = &[
    value("--app", None, OptValue::NonEmpty),
    value("--assignee", Some('a'), OptValue::NonEmpty),
    value("--author", Some('A'), OptValue::NonEmpty),
    value("--base", Some('B'), OptValue::NonEmpty),
    value("--head", Some('H'), OptValue::NonEmpty),
    value("--json", None, OptValue::NonEmpty),
    value("--label", Some('l'), OptValue::NonEmpty),
    value("--limit", Some('L'), OptValue::NonNegative),
    value("--search", Some('S'), OptValue::NonEmpty),
    value("--state", Some('s'), OptValue::GhState),
    value("--repo", Some('R'), OptValue::NonEmpty),
    OptSpec { long: Some("--draft"), short: Some('d'), value: OptValue::OptBool },
];

fn valid_option_value(kind: OptValue, value: &str) -> bool {
    match kind {
        OptValue::Flag | OptValue::OptBool | OptValue::AttachedNonEmpty => false,
        OptValue::Count => {
            let digits = value.strip_prefix('+').or_else(|| value.strip_prefix('-')).unwrap_or(value);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        }
        OptValue::NonNegative => !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()),
        OptValue::NonEmpty => !value.is_empty(),
        OptValue::GhState => matches!(value, "open" | "closed" | "merged" | "all"),
    }
}

fn parse_command_options(args: &[String], specs: &[OptSpec]) -> Option<Vec<String>> {
    let mut positionals = Vec::new();
    let mut i = 0usize;
    let mut parsing = true;
    let mut seen_positional = false;
    while i < args.len() {
        let arg = &args[i];
        if parsing && seen_positional && arg.starts_with('-') {
            return None;
        }
        if parsing && arg == "--" {
            parsing = false;
            i += 1;
            continue;
        }
        if parsing && arg.starts_with("--") {
            let (name, attached) = match arg.find('=') {
                Some(at) => (&arg[..at], Some(&arg[at + 1..])),
                None => (arg.as_str(), None),
            };
            let spec = specs.iter().find(|spec| spec.long == Some(name))?;
            match spec.value {
                OptValue::Flag => {
                    if attached.is_some() {
                        return None;
                    }
                    i += 1;
                }
                OptValue::OptBool => {
                    if let Some(value) = attached
                        && !matches!(value, "true" | "false")
                    {
                        return None;
                    }
                    i += 1;
                }
                OptValue::AttachedNonEmpty => {
                    let Some(value) = attached else {
                        return None;
                    };
                    if value.is_empty() {
                        return None;
                    }
                    i += 1;
                }
                kind => {
                    let value = if let Some(value) = attached {
                        value.to_owned()
                    } else {
                        i += 1;
                        let value = args.get(i)?.clone();
                        if value.starts_with('-') {
                            return None;
                        }
                        value
                    };
                    if !valid_option_value(kind, &value) {
                        return None;
                    }
                    i += 1;
                }
            }
            continue;
        }
        if parsing && arg.starts_with('-') && arg != "-" {
            let shorts: Vec<char> = arg[1..].chars().collect();
            let mut at = 0usize;
            while at < shorts.len() {
                let short = shorts[at];
                let spec = specs.iter().find(|spec| spec.short == Some(short))?;
                match spec.value {
                    OptValue::Flag => at += 1,
                    OptValue::OptBool => {
                        let rest: String = shorts[at + 1..].iter().collect();
                        if rest.is_empty() {
                            at = shorts.len();
                        } else if let Some(value) = rest.strip_prefix('=') {
                            if !matches!(value, "true" | "false") {
                                return None;
                            }
                            at = shorts.len();
                        } else {
                            return None;
                        }
                    }
                    kind => {
                        let rest: String = shorts[at + 1..].iter().collect();
                        let value = if rest.is_empty() {
                            i += 1;
                            let value = args.get(i)?.clone();
                            if value.starts_with('-') {
                                return None;
                            }
                            value
                        } else {
                            if rest.starts_with('-') {
                                return None;
                            }
                            rest
                        };
                        if !valid_option_value(kind, &value) {
                            return None;
                        }
                        at = shorts.len();
                    }
                }
            }
            i += 1;
            continue;
        }
        positionals.push(arg.clone());
        seen_positional = true;
        i += 1;
    }
    Some(positionals)
}

fn sensitive_component(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return true;
    };
    let trimmed = name.trim_end_matches([' ', '.']).to_ascii_lowercase();
    let base = trimmed.split(':').next().unwrap_or(&trimmed);
    base == ".env" || base.starts_with(".env.") || base.ends_with(".pem") || base.ends_with(".key")
}

fn path_has_sensitive_parts(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(name) => sensitive_component(name),
        _ => false,
    })
}

fn relative_escapes(raw: &Path, run_cwd: &Path, base_cwd: &Path) -> bool {
    let mut stack = base_cwd.to_path_buf();
    for part in raw.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !stack.pop() || !stack.starts_with(run_cwd) {
                    return true;
                }
            }
            Component::Normal(name) => stack.push(name),
            Component::Prefix(_) | Component::RootDir => return true,
        }
    }
    !stack.starts_with(run_cwd)
}

fn resolve_inside(raw: &str, run_cwd: &Path, base_cwd: &Path) -> Option<PathBuf> {
    if raw.is_empty() || raw == "-" || raw.starts_with('~') {
        return None;
    }
    let raw_path = Path::new(raw);
    if raw_path.components().any(
        |part| matches!(part, Component::Normal(name) if name.to_str() == Some("~")),
    ) {
        return None;
    }
    let candidate = if raw_path.is_absolute() {
        if raw_path.components().any(|part| matches!(part, Component::ParentDir)) {
            return None;
        }
        let relative = raw_path.strip_prefix(run_cwd).ok()?;
        if path_has_sensitive_parts(relative) {
            return None;
        }
        raw_path.to_path_buf()
    } else {
        if relative_escapes(raw_path, run_cwd, base_cwd) || path_has_sensitive_parts(raw_path) {
            return None;
        }
        base_cwd.join(raw_path)
    };
    let canonical = std::fs::canonicalize(candidate).ok()?;
    if !canonical.starts_with(run_cwd) {
        return None;
    }
    let relative = canonical.strip_prefix(run_cwd).ok()?;
    if path_has_sensitive_parts(relative) {
        return None;
    }
    Some(canonical)
}

fn resolve_command_cwd(run_cwd: &Path, raw: Option<&str>) -> Option<PathBuf> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Some(run_cwd.to_path_buf());
    };
    if raw == "-" || raw.starts_with('~') {
        return None;
    }
    let raw_path = Path::new(raw);
    if raw_path.components().any(
        |part| matches!(part, Component::Normal(name) if name.to_str() == Some("~")),
    ) {
        return None;
    }
    let candidate = if raw_path.is_absolute() {
        if raw_path.components().any(|part| matches!(part, Component::ParentDir)) {
            return None;
        }
        raw_path.to_path_buf()
    } else {
        if relative_escapes(raw_path, run_cwd, run_cwd) {
            return None;
        }
        run_cwd.join(raw_path)
    };
    let canonical = std::fs::canonicalize(candidate).ok()?;
    if !canonical.starts_with(run_cwd) || !canonical.is_dir() {
        return None;
    }
    let relative = canonical.strip_prefix(run_cwd).ok()?;
    if path_has_sensitive_parts(relative) {
        return None;
    }
    Some(canonical)
}

fn paths_inside(paths: &[String], min: usize, run_cwd: &Path, base_cwd: &Path) -> bool {
    paths.len() >= min
        && paths
            .iter()
            .all(|path| resolve_inside(path, run_cwd, base_cwd).is_some())
}

/// The fixed literal read-only commands a Bot may run without a prompt. Paths stay in the run's
/// cwd, sensitive filenames are refused, and only the fixed options of each command are accepted.
fn is_bot_read_command(command: &str, run_cwd: &Path, command_cwd: &Path) -> bool {
    if !command_cwd.starts_with(run_cwd)
        || command_cwd
            .strip_prefix(run_cwd)
            .is_ok_and(path_has_sensitive_parts)
    {
        return false;
    }
    let Some(words) = literal_command_words(command) else {
        return false;
    };
    let args = &words[1..];
    let at = |index: usize| words.get(index).map(String::as_str);
    match at(0) {
        Some("cat") => parse_command_options(args, CAT_OPTS)
            .is_some_and(|paths| paths_inside(&paths, 1, run_cwd, command_cwd)),
        Some("head") => parse_command_options(args, HEAD_OPTS)
            .is_some_and(|paths| paths_inside(&paths, 1, run_cwd, command_cwd)),
        Some("tail") => parse_command_options(args, TAIL_OPTS)
            .is_some_and(|paths| paths_inside(&paths, 1, run_cwd, command_cwd)),
        Some("ls") => parse_command_options(args, LS_OPTS)
            .is_some_and(|paths| paths_inside(&paths, 0, run_cwd, command_cwd)),
        Some("wc") => parse_command_options(args, WC_OPTS)
            .is_some_and(|paths| paths_inside(&paths, 1, run_cwd, command_cwd)),
        Some("grep") => parse_command_options(args, GREP_OPTS).is_some_and(|positionals| {
            positionals.len() >= 2
                && positionals[1..]
                    .iter()
                    .all(|path| resolve_inside(path, run_cwd, command_cwd).is_some())
        }),
        Some("rg") => parse_command_options(args, RG_OPTS).is_some_and(|positionals| {
            !positionals.is_empty()
                && positionals[1..]
                    .iter()
                    .all(|path| resolve_inside(path, run_cwd, command_cwd).is_some())
        }),
        Some("sed") => sed_print_files(args).is_some_and(|files| {
            files
                .iter()
                .all(|path| resolve_inside(path, run_cwd, command_cwd).is_some())
        }),
        Some("git") if at(1) == Some("log") => {
            parse_command_options(&words[2..], GIT_LOG_OPTS).is_some_and(|paths| {
                paths
                    .iter()
                    .all(|path| resolve_inside(path, run_cwd, command_cwd).is_some())
            })
        }
        Some("gh") if at(1) == Some("pr") && at(2) == Some("list") => {
            parse_command_options(&words[3..], GH_PR_LIST_OPTS)
                .is_some_and(|positionals| positionals.is_empty())
        }
        _ => false,
    }
}

fn bot_read_approval(params: &Value, run_cwd: &Path) -> bool {
    let plain = |key: &str| params.get(key).is_none_or(Value::is_null);
    if params.get("kind").and_then(Value::as_str).unwrap_or("command") != "command"
        || !plain("approvalId")
        || !plain("networkApprovalContext")
        || !plain("environmentId")
    {
        return false;
    }
    let Ok(run_cwd) = std::fs::canonicalize(run_cwd) else {
        return false;
    };
    if !run_cwd.is_dir() {
        return false;
    }
    let raw_cwd = match params.get("cwd") {
        None | Some(Value::Null) => None,
        Some(Value::String(cwd)) => Some(cwd.as_str()),
        Some(_) => return false,
    };
    let Some(command_cwd) = resolve_command_cwd(&run_cwd, raw_cwd) else {
        return false;
    };
    params
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| is_bot_read_command(command, &run_cwd, &command_cwd))
}

fn handle_server_request(
    client: &RpcClient,
    id: Value,
    method: &str,
    params: &Value,
    access: AccessMode,
    bot_cwd: Option<&Path>,
    request_input: &Arc<RequestInputFn>,
    slots: &Arc<tokio::sync::Semaphore>,
) {
    let slot = || {
        let permit = Arc::clone(slots).try_acquire_owned().ok();
        if permit.is_none() {
            tracing::warn!(
                target: "zeron_harness::codex",
                "too many pending server requests; refusing {method}"
            );
            client.respond_error(&id, -32000, "client overloaded: too many pending requests");
        }
        permit
    };
    if method == "item/tool/requestUserInput" {
        let questions = user_input_questions(params);
        if questions.is_empty() {
            client.respond(&id, json!({ "answers": {} }));
            return;
        }
        let Some(permit) = slot() else { return };
        let client = client.clone();
        let request_input = Arc::clone(request_input);
        tokio::spawn(async move {
            let _permit = permit;
            let asked: Vec<UserInputQuestion> = questions.iter().map(|(_, q)| q.clone()).collect();
            let answers = (request_input)(asked).await.unwrap_or_default();
            let mut by_id = serde_json::Map::new();
            for (wire_id, q) in &questions {
                let labels: Vec<Value> = answers
                    .iter()
                    .find(|a| a.question_id == q.id)
                    .map(|a| a.labels.iter().cloned().map(Value::String).collect())
                    .unwrap_or_default();
                by_id.insert(wire_id.clone(), json!({ "answers": labels }));
            }
            client.respond(&id, json!({ "answers": by_id }));
        });
        return;
    }
    if method == "mcpServer/elicitation/request" {
        let Some(form) = elicitation::form(params) else {
            let mode = params["mode"].as_str().unwrap_or_default();
            tracing::info!(
                target: "zeron_harness::codex",
                mode, "declining an MCP elicitation Helm can't ask"
            );
            client.respond(&id, elicitation::decline());
            return;
        };
        let Some(permit) = slot() else { return };
        let client = client.clone();
        let request_input = Arc::clone(request_input);
        tokio::spawn(async move {
            let _permit = permit;
            let answers = (request_input)(form.questions.clone())
                .await
                .unwrap_or_default();
            client.respond(&id, form.response(&answers));
        });
        return;
    }
    let reply: fn(&Value, bool) -> Value = match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
            |_, accept| json!({ "decision": if accept { "accept" } else { "decline" } })
        }
        "item/permissions/requestApproval" => |params, accept| {
            json!({
                "permissions": if accept { params["permissions"].clone() } else { json!({}) },
                "scope": "turn",
            })
        },
        _ => {
            tracing::debug!(
                target: "zeron_harness::codex",
                "unhandled server request: {method}"
            );
            client.respond_error(&id, -32601, &format!("unsupported method: {method}"));
            return;
        }
    };
    if let Some(run_cwd) = bot_cwd
        && method == "item/commandExecution/requestApproval"
        && bot_read_approval(params, run_cwd)
    {
        client.respond(&id, reply(params, true));
        return;
    }
    if access.is_read_only() {
        client.respond(&id, reply(params, false));
        return;
    }
    if crate::approval::allowed_without_asking(access, approval_action(method)) {
        client.respond(&id, reply(params, true));
        return;
    }

    let Some(permit) = slot() else { return };
    let question = approval_question(method, params);
    let params = params.clone();
    let client = client.clone();
    let request_input = Arc::clone(request_input);
    tokio::spawn(async move {
        let _permit = permit;
        let answers = (request_input)(vec![question.clone()])
            .await
            .unwrap_or_default();
        let accept = crate::approval::approved(&question, &answers);
        client.respond(&id, reply(&params, accept));
    });
}

fn user_input_questions(params: &Value) -> Vec<(String, UserInputQuestion)> {
    params
        .get("questions")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(ix, q)| {
            let field = |keys: [&str; 3]| {
                keys.iter()
                    .find_map(|k| q.get(*k).and_then(Value::as_str))
                    .unwrap_or("")
                    .to_owned()
            };
            let wire_id = {
                let id = field(["id", "questionId", "question_id"]);
                if id.is_empty() { format!("q{ix}") } else { id }
            };
            let question = UserInputQuestion {
                context: None,
                subject: None,
                note: None,
                id: new_message_id(),
                header: {
                    let h = field(["header", "title", "label"]);
                    if h.is_empty() {
                        "Codex question".into()
                    } else {
                        h
                    }
                },
                question: field(["question", "prompt", "text"]),
                options: q
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|a| a.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .map(|op| match op {
                        Value::String(s) => s.clone(),
                        other => other
                            .get("label")
                            .or_else(|| other.get("value"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .into(),
                    })
                    .collect(),
                prefill: None,
                multiline: false,
                multi_select: ["multiSelect", "multi_select"]
                    .iter()
                    .find_map(|k| q.get(*k).and_then(Value::as_bool))
                    .unwrap_or(false),
            };
            (wire_id, question)
        })
        .collect()
}

fn approval_question(method: &str, params: &Value) -> UserInputQuestion {
    if method.contains("commandExecution") {
        let command = match params.get("command") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        };
        let asked = crate::approval::command("Codex", &shown_command(&command));
        crate::approval::because(asked, params["reason"].as_str(), params["cwd"].as_str())
    } else if method.contains("permissions") {
        let permissions = &params["permissions"];
        let mut asks = Vec::new();
        if permissions.pointer("/network/enabled") == Some(&Value::Bool(true)) {
            asks.push("network access".to_owned());
        }
        let fs = &permissions["fileSystem"];
        for (key, access) in [("write", "write"), ("read", "read")] {
            let paths: Vec<&str> = fs[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !paths.is_empty() {
                asks.push(format!("{access} access to {}", paths.join(", ")));
            }
        }
        for entry in fs["entries"].as_array().into_iter().flatten() {
            if let (Some(access), Some(path)) = (
                entry["access"].as_str().filter(|a| *a != "deny"),
                entry.pointer("/path/path").and_then(Value::as_str),
            ) {
                asks.push(format!("{access} access to {path}"));
            }
        }
        let what = if asks.is_empty() {
            "additional permissions".to_owned()
        } else {
            asks.join("; ")
        };
        let why = params["reason"]
            .as_str()
            .filter(|r| !r.is_empty())
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        crate::approval::question(
            "Approve permissions",
            format!("Codex wants {what}{why}. Allow it?"),
        )
    } else {
        let paths: Vec<&str> = params
            .get("changes")
            .and_then(Value::as_array)
            .map(|a| a.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c.get("path").and_then(Value::as_str))
            .collect();
        crate::approval::because(crate::approval::edit("Codex", &paths), params["reason"].as_str(), None)
    }
}

use crate::{Signal, send_signal, shutdown_child};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steer_stays_in_the_turn() {
        assert!(!CodexHarness::new().steer_stops_tool());
    }

    #[test]
    fn shown_commands_drop_the_login_shell() {
        assert_eq!(
            shown_command("/usr/bin/zsh -lc 'npm run dev'"),
            "npm run dev"
        );
        assert_eq!(
            shown_command("/bin/bash -lc 'echo '\\''hi'\\'' && sleep 5'"),
            "echo 'hi' && sleep 5"
        );
        assert_eq!(shown_command("bash -c \"cargo watch\""), "cargo watch");
        assert_eq!(shown_command("echo beta"), "echo beta");
        assert_eq!(
            shown_command("python -c 'print(1)'"),
            "python -c 'print(1)'"
        );
    }
    use serde_json::json;

    #[test]
    fn current_schema_and_legacy_visibility_are_compatible() {
        let page = json!({"data":[{"model":"current", "hidden":false, "isDefault":true,
            "description":"Current model", "upgrade":"next", "upgradeInfo":{"retirementAt":"2026-12-01"},
            "availabilityNux":{"message":"Available"}, "serviceTiers":["default","fast"],
            "defaultServiceTier":"default", "inputModalities":["text","image"]}], "nextCursor":"next-page"});
        let (models, next) = parse_model_list_page(&page);
        assert_eq!(
            models[0].0.description.as_deref(),
            Some("Current model (upgrade: next)")
        );
        assert!(models[0].1);
        assert_eq!(next.as_deref(), Some("next-page"));
        assert!(!legacy_model_page(&page));
        assert!(legacy_model_page(&json!({"data":[{"model":"old"}]})));
        assert!(!legacy_model_page(&json!({"data":[]})));
    }

    fn run_request(access: AccessMode, plan: bool) -> RunRequest {
        RunRequest {
            mcp: None,
            prompt: String::new(),
            harness: None,
            model: Some("gpt-5.6-sol".into()),
            reasoning: None,
            model_options: serde_json::Map::new(),
            cwd: "/repo".into(),
            access,
            plan,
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

    #[test]
    fn each_access_mode_has_its_own_policy_and_sandbox() {
        let wire = |access, title_only| {
            let (policy, sandbox) = permissions(access, title_only);
            (policy, sandbox_mode(sandbox), sandbox_policy_value(sandbox))
        };
        assert_eq!(
            wire(AccessMode::FullAccess, false),
            ("never", "danger-full-access", json!({"type": "dangerFullAccess"}))
        );
        assert_eq!(
            wire(AccessMode::AutoAcceptEdits, false),
            (
                "untrusted",
                "workspace-write",
                json!({"type": "workspaceWrite", "networkAccess": true})
            )
        );
        assert_eq!(
            wire(AccessMode::Supervised, false),
            ("untrusted", "read-only", json!({"type": "readOnly"}))
        );
        assert_eq!(
            wire(AccessMode::ReadOnly, false),
            ("never", "read-only", json!({"type": "readOnly"}))
        );
        assert_eq!(
            wire(AccessMode::Auto, false),
            (
                "on-request",
                "workspace-write",
                json!({"type": "workspaceWrite", "networkAccess": true})
            )
        );
        assert_eq!(approvals_reviewer(AccessMode::Auto, false), Some("auto_review"));
        assert_eq!(approvals_reviewer(AccessMode::AutoAcceptEdits, false), Some("user"));
        assert_eq!(approvals_reviewer(AccessMode::Supervised, false), Some("user"));
        assert_eq!(approvals_reviewer(AccessMode::FullAccess, false), None);
        for access in AccessMode::ALL {
            assert_eq!(approvals_reviewer(access, true), None);
        }
        for access in AccessMode::ALL {
            assert_eq!(
                wire(access, true),
                ("never", "read-only", json!({"type": "readOnly"}))
            );
        }
    }

    #[test]
    fn a_thread_that_would_ask_less_or_write_more_does_not_start() {
        let thread = |policy: Value, sandbox: &str| json!({"approvalPolicy": policy, "sandbox": {"type": sandbox}});
        let held = |thread: Value, access| {
            let (policy, sandbox) = permissions(access, false);
            holds_to(&thread, policy, sandbox).is_ok()
        };
        assert!(held(thread("untrusted".into(), "readOnly"), AccessMode::Supervised));
        assert!(!held(thread("on-request".into(), "readOnly"), AccessMode::Supervised));
        assert!(!held(thread("never".into(), "workspaceWrite"), AccessMode::AutoAcceptEdits));
        assert!(!held(thread("untrusted".into(), "workspaceWrite"), AccessMode::Supervised));
        assert!(!held(thread("never".into(), "dangerFullAccess"), AccessMode::ReadOnly));
        assert!(held(thread("on-request".into(), "readOnly"), AccessMode::FullAccess), "stricter is fine");
        assert!(held(json!({}), AccessMode::Supervised), "an answer that names neither");
    }

    #[test]
    fn bot_runs_enable_live_web_search_without_raising_access() {
        let mut request = run_request(AccessMode::Supervised, false);
        assert_eq!(bot_web_search(&request, false), None);
        request
            .env
            .insert(zeron_proto::bots::BOT_ENV.into(), "1".into());
        assert_eq!(bot_web_search(&request, false), Some("live"));
        assert_eq!(bot_web_search(&request, true), None, "titles keep web search off");

        let mut full = request.clone();
        full.access = AccessMode::FullAccess;
        assert_eq!(bot_web_search(&full, false), None);

        let mut nemo = request.clone();
        nemo.env
            .insert(zeron_proto::nemo::ORCHESTRATOR_ENV.into(), "1".into());
        assert_eq!(bot_web_search(&nemo, false), None);
    }

    fn slash(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    fn approval_for(command: &str, run_cwd: &Path, command_cwd: Option<&Path>) -> bool {
        let mut params = json!({
            "itemId": "c1",
            "kind": "command",
            "command": command,
            "approvalId": null,
            "networkApprovalContext": null,
            "environmentId": null,
        });
        if let Some(cwd) = command_cwd {
            params["cwd"] = json!(cwd.to_string_lossy());
        }
        bot_read_approval(&params, run_cwd)
    }

    fn read_fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let cwd = root.join("project");
        std::fs::create_dir_all(cwd.join("src")).unwrap();
        std::fs::create_dir_all(root.join("outside-dir")).unwrap();
        for (path, content) in [
            (cwd.join("src/lib.rs"), "fn main() {}\n"),
            (cwd.join("README.md"), "# Project\n"),
            (cwd.join("Cargo.lock"), "version = 3\n"),
            (cwd.join("notes.txt"), "notes\n"),
            (cwd.join("src/notes.txt"), "src notes\n"),
            (cwd.join(".env"), "SECRET=1\n"),
            (cwd.join(".env.local"), "SECRET=2\n"),
            (cwd.join("secret.pem"), "pem\n"),
            (cwd.join("private.key"), "key\n"),
            (cwd.join("src/.env"), "SECRET=3\n"),
            (cwd.join("patterns.txt"), "fn\n"),
            (root.join("outside.txt"), "outside\n"),
            (root.join("outside-dir/notes.txt"), "outside notes\n"),
        ] {
            std::fs::write(path, content).unwrap();
        }
        (temp, root, cwd)
    }

    #[test]
    fn bot_reads_stay_inside_the_run_cwd_and_refuse_sensitive_files() {
        let (_temp, root, cwd) = read_fixture();
        let inside_abs = format!("cat \"{}\"", slash(&cwd.join("README.md")));
        let outside_abs = format!("cat \"{}\"", slash(&root.join("outside.txt")));
        for command in [
            "cat src/lib.rs",
            "cat \"src/lib.rs\"",
            "cat 'src/lib.rs'",
            "cat src/../README.md",
            "cat ./README.md",
            inside_abs.as_str(),
        ] {
            assert!(approval_for(command, &cwd, None), "{command}");
        }
        for command in [
            "cat ../outside.txt".to_string(),
            outside_abs,
            "cat ~/secret.txt".to_string(),
            "cat \"~/secret.txt\"".to_string(),
            "cat .env".to_string(),
            "cat .env.local".to_string(),
            "cat secret.pem".to_string(),
            "cat private.key".to_string(),
            "cat src/.env".to_string(),
            "head -n 5 .env".to_string(),
            "tail -n 5 \"private.key\"".to_string(),
            "ls .env".to_string(),
            "wc -l ../outside.txt".to_string(),
            "grep -n fn .env notes.txt".to_string(),
            "grep -n fn ../outside.txt".to_string(),
            "rg -n fn .env".to_string(),
            "rg -n fn ../outside.txt".to_string(),
            "sed -n '1p' .env".to_string(),
            "git log -- .env".to_string(),
            "git log -- src/../../outside.txt".to_string(),
            "cat \"/etc/passwd\"".to_string(),
            "cat notes.txt > /tmp/x".to_string(),
            "cat $(rm -rf /tmp/x)".to_string(),
            "cat \"$(rm -rf /tmp/x)\"".to_string(),
            "cat \"`rm -rf /tmp/x`\"".to_string(),
            "git log && rm -rf /tmp/x".to_string(),
            "git log; curl https://example.com".to_string(),
        ] {
            assert!(!approval_for(&command, &cwd, None), "{command}");
        }
    }

    #[test]
    fn bot_reads_use_a_fixed_option_list_per_command() {
        let (_temp, _root, cwd) = read_fixture();
        for command in [
            "cat -n README.md",
            "cat -nE README.md",
            "head -n 40 README.md",
            "head -n40 README.md",
            "head --lines=10 README.md",
            "tail -n 20 Cargo.lock",
            "tail -c 100 README.md",
            "ls -la src",
            "ls -lh",
            "ls",
            "ls .",
            "wc -l README.md",
            "wc -lwc README.md",
            "grep -niE \"fn\" src/lib.rs",
            "grep --line-number --ignore-case fn src/lib.rs",
            "rg -nS \"fn\" src/lib.rs",
            "rg -n \"fn\" src",
            "rg --line-number \"fn\"",
            "rg -m 5 \"fn\" src",
            "sed -n '1,20p' src/lib.rs",
            "sed -nE '1,$p' src/lib.rs",
            "git log --oneline -n 10",
            "git log --format='%h %s' -n 5",
            "git log --no-merges --decorate -n 3",
            "git log --name-only -n 2 -- src/lib.rs",
            "gh pr list --limit 5 --json number,title",
            "gh pr list --state open --search \"author:@me\"",
            "gh pr list -L 5 -s all",
            "gh pr list --draft=false",
        ] {
            assert!(approval_for(command, &cwd, None), "{command}");
        }
        for command in [
            "rg --hidden pattern",
            "rg -u pattern",
            "rg -uu pattern",
            "rg --no-ignore pattern",
            "rg --no-ignore-vcs pattern",
            "rg -f patterns.txt",
            "rg --file patterns.txt",
            "rg --ignore-file .gitignore pattern",
            "rg --pre rm pattern",
            "rg --hostname-bin=rm pattern",
            "rg -z pattern",
            "rg --search-zip pattern",
            "grep -r pattern .",
            "grep -R pattern .",
            "grep --recursive pattern .",
            "grep -d recurse pattern .",
            "grep -f patterns.txt README.md",
            "grep --file patterns.txt README.md",
            "grep --exclude-from patterns.txt README.md",
            "wc --files0-from=list.txt",
            "wc --files0-from list.txt",
            "git log --outpu=/tmp/x",
            "git log --output=/tmp/x",
            "git log --outpu /tmp/x",
            "git log --format --output=/tmp/x",
            "git log --pretty --output=/tmp/x",
            "git log --git-dir=/tmp",
            "git log --work-tree=/tmp",
            "git log --ext-diff",
            "git log --show-signature",
            "git log --max-c=10",
            "git log -p",
            "git log HEAD",
            "gh pr list --web",
            "gh pr list -w",
            "gh pr list --we",
            "gh pr list --jq env",
            "gh pr list --search --web",
            "gh pr list --limit 5 extra",
            "gh pr list --template x",
            "gh pr list --json",
            "gh pr list --limit abc",
            "head --lines=../../outside.txt",
            "head -n -5 README.md",
            "head -n 10 ../outside.txt",
            "head README.md -q",
            "cat README.md -- notes.txt",
            "grep pattern -n src/lib.rs",
            "rg pattern --no-ignore",
            "rg -m -1 pattern",
        ] {
            assert!(!approval_for(command, &cwd, None), "{command}");
        }
    }

    #[test]
    fn bot_read_approval_uses_command_cwd_and_plain_requests() {
        let (_temp, root, cwd) = read_fixture();
        let inside_dir = cwd.join("src");
        let outside_dir = root.join("outside-dir");
        assert!(approval_for("cat notes.txt", &cwd, Some(&inside_dir)));
        assert!(approval_for("cat ../README.md", &cwd, Some(&inside_dir)));
        assert!(!approval_for("cat ../../outside.txt", &cwd, Some(&inside_dir)));
        assert!(!approval_for("cat notes.txt", &cwd, Some(&outside_dir)));
        assert!(approval_for("cat notes.txt", &cwd, None));
        assert!(approval_for("cat notes.txt", &cwd, Some(Path::new("src/.."))));
        assert!(!approval_for("cat notes.txt", &cwd, Some(Path::new("~/somewhere"))));
        assert!(!approval_for("cat notes.txt", &cwd, Some(Path::new("../outside"))));
        #[cfg(unix)]
        {
            let link = cwd.join("out-dir-link");
            std::os::unix::fs::symlink(&outside_dir, &link).unwrap();
            assert!(!approval_for("cat notes.txt", &cwd, Some(&link)));
        }

        let plain = json!({
            "itemId": "c1",
            "kind": "command",
            "command": "git log --oneline -n 10",
            "approvalId": null,
            "networkApprovalContext": null,
            "environmentId": null,
        });
        assert!(bot_read_approval(&plain, &cwd));
        for (key, value) in [
            ("approvalId", json!("sandbox-retry")),
            ("networkApprovalContext", json!({"host": "example.com"})),
            ("environmentId", json!("remote")),
            ("kind", json!("writeStdin")),
            ("cwd", json!(42)),
        ] {
            let mut changed = plain.clone();
            changed[key] = value;
            assert!(!bot_read_approval(&changed, &cwd), "{key}");
        }
        let mut write = plain;
        write["command"] = json!("rm -rf /tmp/x");
        assert!(!bot_read_approval(&write, &cwd));
    }

    #[cfg(unix)]
    #[test]
    fn bot_reads_follow_symlinks_inside_the_run_cwd_only() {
        use std::os::unix::fs::symlink;

        let (_temp, root, cwd) = read_fixture();
        symlink(cwd.join("notes.txt"), cwd.join("inside-link.txt")).unwrap();
        symlink(root.join("outside.txt"), cwd.join("out-link.txt")).unwrap();
        symlink(cwd.join(".env"), cwd.join("harmless.txt")).unwrap();
        symlink(root.join("outside-dir"), cwd.join("out-dir")).unwrap();

        assert!(approval_for("cat inside-link.txt", &cwd, None));
        for command in [
            "cat out-link.txt",
            "cat harmless.txt",
            "cat out-dir/notes.txt",
        ] {
            assert!(!approval_for(command, &cwd, None), "{command}");
        }
    }

    #[test]
    fn projectless_scratch_cwd_reads_stay_in_the_scratch_folder() {
        let temp = tempfile::tempdir().unwrap();
        let virtual_cwd =
            zeron_proto::projectless::scratch_cwd("bot-projectless-12345678", chrono::Utc::now());
        let folder = virtual_cwd.rsplit('/').next().unwrap();
        let scratch = temp.path().join("data").join("scratch").join(folder);
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(scratch.join("notes.txt"), "scratch notes\n").unwrap();
        let outside = temp.path().join("data").join("outside.txt");
        std::fs::write(&outside, "outside\n").unwrap();
        let run_cwd = std::fs::canonicalize(&scratch).unwrap();

        assert!(approval_for("cat notes.txt", &run_cwd, None));
        assert!(approval_for("ls", &run_cwd, None));
        assert!(!approval_for("cat ../outside.txt", &run_cwd, None));
        assert!(!approval_for(
            &format!("cat \"{}\"", slash(&outside)),
            &run_cwd,
            None
        ));
    }

    #[test]
    fn auto_accept_edits_accepts_file_changes_and_asks_the_rest() {
        use crate::approval::allowed_without_asking;
        let methods = [
            "item/fileChange/requestApproval",
            "item/commandExecution/requestApproval",
            "item/permissions/requestApproval",
        ];
        let allowed = |access| {
            methods.map(|method| allowed_without_asking(access, approval_action(method)))
        };
        assert_eq!(allowed(AccessMode::FullAccess), [true, true, true]);
        assert_eq!(allowed(AccessMode::AutoAcceptEdits), [true, false, false]);
        assert_eq!(allowed(AccessMode::Supervised), [false, false, false]);
        assert_eq!(allowed(AccessMode::Auto), [false, false, false]);
    }

    #[test]
    fn access_and_plan_changes_apply_in_place() {
        let harness = CodexHarness::new();
        let live = run_request(AccessMode::FullAccess, false);
        let plan_full = run_request(AccessMode::FullAccess, true);
        assert!(!harness.same_runtime(&live, &plan_full));
        assert!(harness.reconfigures_in_place(&live, &plan_full));
        for next in [
            run_request(AccessMode::Supervised, false),
            run_request(AccessMode::AutoAcceptEdits, false),
        ] {
            assert!(!harness.same_runtime(&live, &next), "{next:?}");
            assert!(!harness.reconfigures_in_place(&live, &next), "{next:?}");
        }
        let supervised = run_request(AccessMode::Supervised, false);
        let auto_edits = run_request(AccessMode::AutoAcceptEdits, false);
        assert!(harness.reconfigures_in_place(&supervised, &auto_edits));
        let mut auto = run_request(AccessMode::Supervised, false);
        auto.access = zeron_proto::AccessMode::FullAccess;
        assert!(harness.same_runtime(&live, &auto));
        let mut moved = run_request(AccessMode::Supervised, false);
        moved.cwd = "/elsewhere".into();
        assert!(!harness.reconfigures_in_place(&live, &moved));
        let mut code_mode = run_request(AccessMode::FullAccess, false);
        code_mode.code_mode = true;
        assert!(!harness.same_runtime(&live, &code_mode));
        assert!(!harness.reconfigures_in_place(&live, &code_mode));
        let mut zeron_only = run_request(AccessMode::FullAccess, false);
        zeron_only.zeron_mcp_only = true;
        assert!(!harness.same_runtime(&live, &zeron_only));
        assert!(!harness.reconfigures_in_place(&live, &zeron_only));
        assert_eq!(harness.access_modes(), AccessMode::ALL);
        assert!(harness.supports_plan());
    }

    #[test]
    fn collaboration_modes_repeat_the_turn_model_and_effort() {
        assert_eq!(
            collaboration_mode(true, "gpt-5.6-sol", Some("high")),
            json!({"mode": "plan", "settings": {
                "model": "gpt-5.6-sol", "reasoning_effort": "high", "developer_instructions": null,
            }})
        );
        assert_eq!(
            collaboration_mode(false, "gpt-5.6-sol", None),
            json!({"mode": "default", "settings": {
                "model": "gpt-5.6-sol", "reasoning_effort": null, "developer_instructions": null,
            }})
        );
    }

    #[test]
    fn approval_questions_are_yes_no() {
        let q = approval_question(
            "item/commandExecution/requestApproval",
            &json!({"itemId": "c1", "command": "rm -rf /tmp/x"}),
        );
        assert_eq!(q.header, "Approve command");
        assert_eq!(q.question, "Codex wants to run `rm -rf /tmp/x`. Allow it?");
        assert_eq!(q.options, vec!["Yes".to_string(), "No".to_string()]);
        assert!(!q.multi_select);

        let q = approval_question(
            "item/fileChange/requestApproval",
            &json!({"changes": [{"path": "/a.rs"}, {"path": "/b.rs"}]}),
        );
        assert_eq!(q.header, "Approve file change");
        assert!(q.question.contains("/a.rs, /b.rs"));

        let q = approval_question(
            "item/commandExecution/requestApproval",
            &json!({"command": ["git", "push", "--force"]}),
        );
        assert!(q.question.contains("git push --force"));

        let q = approval_question(
            "item/permissions/requestApproval",
            &json!({"reason": "install deps", "permissions": {
                "network": {"enabled": true},
                "fileSystem": {"write": ["/repo/.cache"], "entries": [
                    {"access": "read", "path": {"type": "path", "path": "/etc/hosts"}},
                    {"access": "deny", "path": {"type": "path", "path": "/secret"}}
                ]}
            }}),
        );
        assert_eq!(q.header, "Approve permissions");
        assert_eq!(
            q.question,
            "Codex wants network access; write access to /repo/.cache; read access to /etc/hosts (install deps). Allow it?"
        );
    }

    #[test]
    fn only_a_known_old_cli_is_turned_away() {
        assert!(check_codex_version(None).is_ok());
        assert!(check_codex_version(Some(&semver::Version::new(0, 164, 0))).is_ok());
        assert!(check_codex_version(Some(&MIN_CODEX_VERSION)).is_ok());
        let alpha = semver::Version::parse("0.146.0-alpha.2").unwrap();
        assert!(check_codex_version(Some(&alpha)).is_ok());
        let old_alpha = semver::Version::parse("0.145.0-alpha.9").unwrap();
        assert!(check_codex_version(Some(&old_alpha)).is_err());
        let err = check_codex_version(Some(&semver::Version::new(0, 120, 3)))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Codex CLI 0.120.3 is too old") && err.contains("0.146.0"),
            "{err}"
        );
    }

    #[test]
    fn only_a_missing_conversation_starts_fresh() {
        let protocol = |m: &str| HarnessError::Protocol(m.into());
        for (gone, reason) in [
            (
                "thread/resume: no rollout found for thread id 019a0000-0000-7000-8000-000000000000 (code -32600)",
                "it isn't saved on this device",
            ),
            (
                "thread/resume: thread not found: abc",
                "it isn't saved on this device",
            ),
            (
                "thread/resume: failed to read thread: thread-store internal error: failed to read session metadata /h/sessions/2026/10/23/rollout-x.jsonl: rollout at /h/sessions/2026/10/23/rollout-x.jsonl is empty (code -32603)",
                "its saved history is empty",
            ),
            (
                "thread/resume: failed to read thread: thread-store internal error: failed to read session metadata /h/sessions/2026/10/23/rollout-x.jsonl: stream did not contain valid UTF-8 (code -32603)",
                "its saved history couldn't be read",
            ),
            (
                "thread/resume: invalid session id: invalid character: expected an optional prefix of `urn:uuid:` (code -32600)",
                "Codex doesn't recognize its id",
            ),
        ] {
            assert_eq!(
                resume_unrecoverable(&protocol(gone)),
                Some(reason),
                "{gone}"
            );
        }
        for keep in [
            "thread/resume: app-server exited before responding",
            "thread/resume: app-server stdin closed",
            "thread/resume: failed to load configuration",
            "thread/resume: session x is archived. Run `codex unarchive x` to unarchive it first.",
            "thread/resume: failed to open /repo/AGENTS.md: entity not found (code -32603)",
            "thread/resume: environment variable not found: MY_PROVIDER_KEY (code -32603)",
            "thread/resume: model provider `corp` not found (code -32600)",
            "thread/resume: failed to read thread: thread-store internal error: failed to read session metadata /h/sessions/2026/10/23/rollout-x.jsonl: Permission denied (os error 13) (code -32603)",
            "thread/resume: failed to read thread: thread-store internal error: rollout at /h/sessions/2026/10/23/rollout-x.jsonl is locked (code -32603)",
            "thread/resume: failed to read thread: thread-store internal error: Too many open files (os error 24) (code -32603)",
            "thread/resume: failed to read thread: thread-store internal error: something new (code -32603)",
        ] {
            assert_eq!(resume_unrecoverable(&protocol(keep)), None, "{keep}");
        }
        assert!(transport_lost(&protocol(
            "thread/start: app-server exited before responding"
        )));
        assert!(transport_lost(&protocol(
            "thread/resume: app-server stdin closed (Broken pipe (os error 32))"
        )));
        assert_eq!(
            resume_unrecoverable(&protocol(
                "thread/resume: app-server stdin closed (Broken pipe (os error 32))"
            )),
            None
        );
        assert!(!transport_lost(&protocol("thread/start: bad request")));
    }

    #[test]
    fn model_page_skips_hidden_and_unknown_efforts() {
        let page = json!({
            "data": [
                {
                    "id": "hidden",
                    "model": "hidden",
                    "displayName": "Hidden",
                    "hidden": true,
                    "supportedReasoningEfforts": [{ "reasoningEffort": "high" }]
                },
                {
                    "id": "gpt-6-astra",
                    "model": "gpt-6-astra",
                    "displayName": "GPT-6-Astra",
                    "description": "  Most capable  ",
                    "hidden": false,
                    "supportedReasoningEfforts": [
                        { "reasoningEffort": "high" },
                        { "reasoningEffort": "persistent" },
                        { "reasoningEffort": "future" }
                    ],
                    "serviceTiers": [{ "id": "priority", "name": "Fast" }],
                    "additionalSpeedTiers": ["fast"],
                    "defaultServiceTier": null,
                    "isDefault": true
                }
            ],
            "nextCursor": "next"
        });
        let (models, cursor) = parse_model_list_page(&page);
        assert_eq!(cursor.as_deref(), Some("next"));
        assert_eq!(models.len(), 1);
        let (astra, is_default) = &models[0];
        assert_eq!(astra.id, "gpt-6-astra");
        assert_eq!(astra.description.as_deref(), Some("Most capable"));
        assert_eq!(
            astra.reasoning_levels,
            vec![ReasoningLevel::High, ReasoningLevel::Persistent]
        );
        assert!(*is_default);
        assert_eq!(astra.options[0].choices.len(), 2);
        assert_eq!(astra.options[0].choices[1].id, "fast");
    }

    #[test]
    fn turn_router_never_revives_completed_turns() {
        let mut r = TurnRouter::default();
        r.note_completed("t-1");
        r.adopt_started("t-1".into());
        assert_eq!(r.active, None);
        r.note_started("t-1".into());
        assert_eq!(r.active, None);

        r.note_started("t-2".into());
        assert_eq!(r.active.as_deref(), Some("t-2"));
        r.note_started("t-3".into());
        assert_eq!(r.active.as_deref(), Some("t-3"));
        assert!(r.is_completed("t-2"));
    }
}

#[cfg(test)]
mod mcp_injection_tests {
    use super::*;

    #[test]
    fn an_engine_served_zeron_server_is_codex_http() {
        let mcp = zeron_proto::McpServer {
            name: "zeron".into(),
            command: "/opt/zeron/helm-ade-engine".into(),
            args: vec!["mcp-proxy".into()],
            env: Default::default(),
            http: Some(zeron_proto::McpHttp {
                url: "http://127.0.0.1:4321/mcp".into(),
                headers: [("Authorization".to_owned(), "Bearer t".to_owned())]
                    .into_iter()
                    .collect(),
            }),
        };
        let overrides: std::collections::HashMap<String, Value> =
            codex_mcp_overrides(&mcp).into_iter().collect();
        assert_eq!(overrides["mcp_servers.zeron.url"], "http://127.0.0.1:4321/mcp");
        assert_eq!(overrides["mcp_servers.zeron.http_headers"]["Authorization"], "Bearer t");
        assert!(!overrides.contains_key("mcp_servers.zeron.command"));
        assert!(!overrides.contains_key("mcp_servers.zeron.env"));
        assert_eq!(overrides["mcp_servers.zeron.default_tools_approval_mode"], "approve");
        assert_eq!(overrides["mcp_servers.zeron.tool_timeout_sec"], ZERON_TOOL_TIMEOUT_SECS);
    }

    #[test]
    fn codex_mcp_overrides_use_the_dotted_mcp_servers_keys() {
        let mcp = zeron_proto::McpServer {
            name: "zeron".into(),
            command: "/opt/zeron/helm-ade".into(),
            args: vec!["mcp".into()],
            env: [("HELM_ADE_CHAT_ID".to_owned(), "chat-1".to_owned())]
                .into_iter()
                .collect(),
            http: None,
        };
        let overrides: serde_json::Map<String, Value> =
            codex_mcp_overrides(&mcp).into_iter().collect();
        assert_eq!(overrides["mcp_servers.zeron.command"], "/opt/zeron/helm-ade");
        assert_eq!(overrides["mcp_servers.zeron.args"], json!(["mcp"]));
        assert_eq!(
            overrides["mcp_servers.zeron.env"],
            json!({ "HELM_ADE_CHAT_ID": "chat-1" })
        );
        assert_eq!(
            overrides["mcp_servers.zeron.default_tools_approval_mode"],
            "approve"
        );
        assert!(overrides["mcp_servers.zeron.tool_timeout_sec"].as_u64().unwrap() > 3600);
        assert_eq!(overrides["mcp_servers.zeron.startup_timeout_sec"], 30);
    }
    #[test]
    fn codex_extra_mcp_overrides_leave_approval_to_the_access_mode() {
        let extra = zeron_proto::McpServer {
            name: "plugin-focus".into(),
            command: "/data/plugins/.loaded/focus/0123/bin/server".into(),
            args: vec!["--stdio".into()],
            env: [("FOCUS".to_owned(), "1".to_owned())].into_iter().collect(),
            http: None,
        };
        let overrides: serde_json::Map<String, Value> =
            codex_extra_mcp_overrides(&[extra]).into_iter().collect();
        assert_eq!(
            overrides["mcp_servers.plugin-focus.command"],
            "/data/plugins/.loaded/focus/0123/bin/server"
        );
        assert_eq!(
            overrides["mcp_servers.plugin-focus.args"],
            json!(["--stdio"])
        );
        assert_eq!(
            overrides["mcp_servers.plugin-focus.env"],
            json!({ "FOCUS": "1" })
        );
        assert!(
            !overrides
                .keys()
                .any(|k| k.ends_with("default_tools_approval_mode")),
            "a plugin's tools are never pre-approved"
        );
        assert_eq!(overrides["mcp_servers.plugin-focus.startup_timeout_sec"], 30);
        assert_eq!(overrides.len(), 4);
    }

    #[test]
    fn codex_extra_mcp_overrides_emit_http_url_headers_and_startup_timeout_without_auto_approve() {
        let http_extra = zeron_proto::McpServer {
            name: "linear".into(),
            command: "/opt/zeron/helm-ade".into(),
            args: vec!["mcp-proxy".into()],
            env: Default::default(),
            http: Some(zeron_proto::McpHttp {
                url: "http://127.0.0.1:43210/mcp/server/linear".into(),
                headers: [("Authorization".into(), "Bearer run-token".into())].into(),
            }),
        };
        let overrides: serde_json::Map<String, Value> =
            codex_extra_mcp_overrides(&[http_extra]).into_iter().collect();
        assert_eq!(
            overrides["mcp_servers.linear.url"],
            "http://127.0.0.1:43210/mcp/server/linear"
        );
        assert_eq!(
            overrides["mcp_servers.linear.http_headers"],
            json!({ "Authorization": "Bearer run-token" })
        );
        assert_eq!(overrides["mcp_servers.linear.startup_timeout_sec"], 30);
        assert!(!overrides.contains_key("mcp_servers.linear.command"));
        assert!(!overrides.contains_key("mcp_servers.linear.default_tools_approval_mode"));
        assert!(!overrides.contains_key("mcp_servers.linear.tool_timeout_sec"));
        assert_eq!(overrides.len(), 3);
    }
}

#[cfg(test)]
mod skill_discovery_tests {
    use super::*;
    #[test]
    fn selected_skills_use_native_identity_for_initial_and_steered_inputs() {
        use zeron_proto::invocation::Invocation;
        let a = Invocation::Skill {
            command: None,
            name: "review".into(),
            path: "/repo/a b/SKILL.md".into(),
        };
        let b = Invocation::Skill {
            command: None,
            name: "review".into(),
            path: "/repo/other/SKILL.md".into(),
        };
        let raw = format!("Use {} then {} and {}", a.link(), b.link(), a.link());
        let input = prompt_input(&raw);
        assert_eq!(input.as_array().unwrap().len(), 3);
        assert_eq!(
            input[1],
            json!({"type":"skill","name":"review","path":"/repo/a b/SKILL.md"})
        );
        assert_eq!(input[2]["path"], "/repo/other/SKILL.md");
        assert!(!input[0]["text"].as_str().unwrap().contains("zeron-invoke:"));
        for raw in [
            "$review".into(),
            format!("`{}`", a.link()),
            format!("\\{}", a.link()),
            format!("![skill example {}](example.png)", a.link()),
            format!("    {}", a.link()),
        ] {
            let input = prompt_input(&raw);
            assert_eq!(input.as_array().unwrap().len(), 1);
            assert_eq!(input[0]["text"], raw);
        }
        let command = Invocation::Command {
            name: "review".into(),
        };
        assert_eq!(
            command_request(&format!("  {} check", command.link()), "t")
                .unwrap()
                .unwrap()
                .0,
            "review/start"
        );
        assert!(command_request(&format!("/review {}", a.link()), "t").is_err());
    }

    #[test]
    fn backtick_labels_keep_native_skill_identity_with_repeated_selections() {
        use zeron_proto::invocation::{Invocation, harness_prompt};
        let skill = Invocation::Skill {
            command: None,
            name: "review`ui".into(),
            path: "/repo/é skill/SKILL.md".into(),
        };
        let file = zeron_proto::file_mentions::local_file_link("src/a`b.rs", false);
        let raw = format!("{} on {file} and {}", skill.link(), skill.link());
        let input = prompt_input(&harness_prompt(&raw, HarnessId::Codex));
        assert_eq!(input.as_array().unwrap().len(), 2);
        assert_eq!(
            input[1],
            json!({"type":"skill", "name":"review`ui", "path":"/repo/é skill/SKILL.md"})
        );
        let text = input[0]["text"].as_str().unwrap();
        assert!(!text.contains("zeron-invoke:"));
        assert!(!text.contains("zeron-file:"));
        assert_eq!(text.matches("/repo/%C3%A9%20skill/SKILL.md").count(), 2);
    }

    #[test]
    fn commands_map_arguments_and_leave_inline_mentions_literal() {
        assert!(
            command_request("please /review this", "t")
                .unwrap()
                .is_none()
        );
        for code in [
            "    /review",
            "\t/review",
            "\n    /compact",
            "\u{a0}/review",
            "`/review`",
            "```\n/review\n```",
        ] {
            assert!(command_request(code, "t").unwrap().is_none());
        }
        assert!(command_request("/tmp/file.rs", "t").unwrap().is_none());
        assert!(command_request("/tmp", "t").unwrap().is_none());
        assert!(command_request("/compact extra", "t").is_err());
        assert!(command_request("/model", "t").is_err());
        let (method, params) = command_request("/review check errors", "t")
            .unwrap()
            .unwrap();
        assert_eq!(method, "review/start");
        assert_eq!(
            params["target"],
            json!({"type":"custom","instructions":"check errors"})
        );
        assert_eq!(params["delivery"], "inline");
    }

    #[test]
    fn catalog_rejects_invalid_identities_without_changing_valid_names() {
        use zeron_proto::invocation::{Invocation, invocation_links};
        let mut entries = vec![];
        for name in [
            "",
            "two words",
            " padded",
            "padded ",
            "line\nbreak",
            "tab\tname",
            "nul\0name",
            "non\u{a0}breaking",
        ] {
            entries.push(json!({"name":name,"path":"/repo/SKILL.md"}));
        }
        for path in ["", "/repo/line\nbreak/SKILL.md", "/repo/\0/SKILL.md"] {
            entries.push(json!({"name":"invalid-path","path":path}));
        }
        for (name, path) in [
            (r"review[ui]\draft`", "/repo/é skill/SKILL.md"),
            ("审查-é", "harness-skill:custom:审查-é"),
        ] {
            entries.push(json!({"name":name,"path":path}));
        }
        let skills = parse_skills(&json!({"data":[{"skills":entries}]}));
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, r"review[ui]\draft`");
        assert_eq!(skills[1].path, "harness-skill:custom:审查-é");
        for skill in skills {
            let invocation = Invocation::Skill {
                name: skill.name,
                path: skill.path,
                command: skill.command,
            };
            assert_eq!(invocation_links(&invocation.link())[0].1, invocation);
        }
    }

    #[test]
    fn preserves_paths_enabled_state_and_duplicate_names() {
        let value = json!({"data": [{"skills": [
            {"name":"review", "path":"/a/SKILL.md", "description":"A", "enabled":true},
            {"name":"review", "path":"/b/SKILL.md", "description":"B", "enabled":false},
            {"name":"review", "path":"/a/SKILL.md", "description":"duplicate"}
        ]}]});
        let skills = parse_skills(&value);
        assert_eq!(skills.len(), 2);
        assert_ne!(skills[0].path, skills[1].path);
        assert!(!skills[1].enabled);
    }
}
