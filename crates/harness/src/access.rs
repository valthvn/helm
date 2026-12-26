//! What each agent does with each access level: the native setting that holds it to the level, or why it has none.
//! The one table behind [`crate::Harness::access_modes`], the engine's descriptors, Helm's MCP tools and the interface.

use zeron_proto::{AccessMode, HarnessId};

/// Why an agent has no such level. A level it lacks is never run as a wider one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lacks {
    /// Nothing Helm can set keeps it from changing things.
    ReadOnly,
    /// It acts without asking, or Helm has no way to make it ask.
    Asking,
    /// It asks about edits like about anything else.
    EditsApart,
    /// It has no reviewer of its own.
    Reviewer,
}

impl Lacks {
    pub fn slug(self) -> &'static str {
        match self {
            Lacks::ReadOnly => "read-only",
            Lacks::Asking => "asking",
            Lacks::EditsApart => "edits-apart",
            Lacks::Reviewer => "reviewer",
        }
    }

    pub fn reason(self) -> &'static str {
        match self {
            Lacks::ReadOnly => "Helm has no way to hold it to reading",
            Lacks::Asking => "it has no way to ask before it acts",
            Lacks::EditsApart => "it can't tell edits from its other actions",
            Lacks::Reviewer => "it has no reviewer of its own",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// The agent's own setting, as Helm gives it.
    Native(&'static str),
    Lacks(Lacks),
}

use Lacks::*;
use Support::{Lacks as No, Native};

const FULL_ONLY: [Support; 5] = [No(ReadOnly), No(Asking), No(Asking), No(Reviewer), Native("its default: it never asks")];
const ASK_OR_FULL: [Support; 5] = [
    No(ReadOnly),
    Native("Helm asks for each ACP permission request"),
    No(EditsApart),
    No(Reviewer),
    Native("Helm answers yes to each ACP permission request"),
];

/// One row per agent, in the order of [`AccessMode::ALL`].
const fn row(agent: HarnessId) -> [Support; 5] {
    match agent {
        HarnessId::ClaudeCode => [
            Native("--tools with only its reading tools, --strict-mcp-config, and Helm refuses the rest"),
            Native("--permission-mode default"),
            Native("--permission-mode acceptEdits"),
            Native("--permission-mode auto"),
            Native("--permission-mode default, and Helm answers yes"),
        ],
        HarnessId::Codex => [
            Native("sandbox read-only, approvalPolicy never, web search and MCP servers off"),
            Native("sandbox read-only, approvalPolicy untrusted"),
            Native("sandbox workspace-write, approvalPolicy untrusted, and Helm answers yes to file changes"),
            Native("sandbox workspace-write, approvalPolicy on-request, approvalsReviewer auto_review"),
            Native("sandbox danger-full-access, approvalPolicy never"),
        ],
        HarnessId::Opencode => [
            Native("permission rules: deny everything but reading and searching"),
            Native("permission rules: ask for edits, commands and the web"),
            Native("permission rules: ask for commands and the web"),
            No(Reviewer),
            Native("its default rules, and Helm answers yes"),
        ],
        HarnessId::Muse => [
            Native("--disable-shell --disable-write, permissionProfile :read-only, approvalMode denyUnmatched"),
            Native("permissionProfile :ask-me, approvalMode promptUnmatched"),
            No(EditsApart),
            No(Reviewer),
            Native("--disable-sandbox, permissionProfile :unrestricted, approvalMode allowAll"),
        ],
        HarnessId::Antigravity => [
            No(ReadOnly),
            Native("mode default"),
            Native("mode default, and Helm answers yes to edits"),
            Native("mode auto"),
            Native("--dangerously-skip-permissions"),
        ],
        HarnessId::Grok => [No(ReadOnly), No(Asking), No(Asking), Native("autoMode"), Native("yoloMode")],
        HarnessId::Fx | HarnessId::Registry(_) => ASK_OR_FULL,
        HarnessId::Mock => [Native("mock"); 5],
        HarnessId::Cursor
        | HarnessId::Devin
        | HarnessId::Hermes
        | HarnessId::Pi
        | HarnessId::Omp
        | HarnessId::Unrecognized(_) => FULL_ONLY,
    }
}

pub fn support(agent: HarnessId, mode: AccessMode) -> Support {
    let at = AccessMode::ALL.iter().position(|m| *m == mode).unwrap_or(0);
    row(agent)[at]
}

/// The levels an agent has, from the strictest to the widest.
pub fn offered(agent: HarnessId) -> Vec<AccessMode> {
    AccessMode::ALL.into_iter().filter(|mode| matches!(support(agent, *mode), Native(_))).collect()
}

/// Why this agent can't run in `mode`, for the person or the agent that asked.
pub fn refusal(name: &str, agent: HarnessId, mode: AccessMode) -> String {
    let why = match support(agent, mode) {
        No(lacks) => format!(": {}", lacks.reason()),
        Native(_) => String::new(),
    };
    format!(
        "{name} can't run in {}{why}, and Helm never gives it more. Choose another access mode or agent.",
        mode.label()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_agent_runs_in_full_access_and_only_what_it_has_is_offered() {
        for agent in [HarnessId::ClaudeCode, HarnessId::Codex, HarnessId::Cursor, HarnessId::Pi, HarnessId::Grok] {
            assert!(offered(agent).contains(&AccessMode::FullAccess), "{agent:?}");
        }
        assert_eq!(offered(HarnessId::ClaudeCode), AccessMode::ALL);
        assert_eq!(offered(HarnessId::Cursor), [AccessMode::FullAccess]);
        assert!(!offered(HarnessId::Opencode).contains(&AccessMode::Auto));
        assert_eq!(
            refusal("Pi", HarnessId::Pi, AccessMode::Supervised),
            "Pi can't run in Supervised: it has no way to ask before it acts, and Helm never gives it more. \
             Choose another access mode or agent."
        );
    }
}
