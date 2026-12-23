#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderProblem {
    SignedOut,
    LimitReached,
}

impl ProviderProblem {
    pub fn action_label(self) -> &'static str {
        "Log in"
    }
}

const SIGNED_OUT: &[&str] = &[
    "isn't signed in",
    "is not signed in",
    "not signed in",
    "not logged in",
    "please run /login",
    "run `claude login`",
    "run codex login",
    "authentication failed",
    "authentication_error",
    "sign in to claude again",
    "sign in again",
    "log in again",
    "invalid api key",
    "invalid x-api-key",
    "oauth token has expired",
    "token has expired",
    "token expired",
    "refresh token",
    "unauthorized",
    "http 401",
    "status 401",
    "(401)",
    "401 ",
    "logged out",
];

const LIMIT_REACHED: &[&str] = &[
    "usage limit",
    "limit reached",
    "rate limit",
    "rate-limit",
    "you've hit your",
    "you have hit your",
    "hit your limit",
    "quota",
    "http 429",
    "status 429",
    "(429)",
    "too many requests",
];

pub fn provider_problem(message: &str) -> Option<ProviderProblem> {
    let text = message.to_ascii_lowercase();
    if text.contains("out of credits") {
        return None;
    }
    if SIGNED_OUT.iter().any(|needle| text.contains(needle)) {
        return Some(ProviderProblem::SignedOut);
    }
    if LIMIT_REACHED.iter().any(|needle| text.contains(needle)) {
        return Some(ProviderProblem::LimitReached);
    }
    None
}

/// Whether an agent stopped because the subscription's allowance is used up, which only time or another subscription
/// mends. Being asked to slow down, an overloaded service or a full context is something else.
pub fn out_of_quota(message: &str) -> bool {
    let text = message.to_ascii_lowercase();
    if ["rate limit reached", "context", "retrying", "maximum output"].iter().any(|other| text.contains(other)) {
        return false;
    }
    let ran_out = [
        "usage limit",
        "limit reached",
        "out of credits",
        "out of extra usage",
        "insufficient_quota",
        "exceeded your current quota",
        "quota exceeded",
        "quota exhausted",
    ];
    ran_out.iter().any(|needle| text.contains(needle))
        || (text.contains("hit your") && text.contains("limit"))
        || (text.contains("rate_limit_error") && text.contains("resets"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_errors_the_harnesses_and_engine_write() {
        for signed_out in [
            "Claude Code isn't signed in. Sign in with Claude or add an Anthropic API key in Settings → Providers, then send again.",
            "Codex isn't signed in. Sign in with ChatGPT or add an OpenAI API key in Settings → Providers, then send again.",
            "Authentication failed — sign in to Claude again.",
            "Invalid API key · Please run /login",
            "OAuth token has expired. Please obtain a new token or refresh your existing token.",
            "Not logged in · Please run /login",
        ] {
            assert_eq!(
                provider_problem(signed_out),
                Some(ProviderProblem::SignedOut),
                "{signed_out}"
            );
        }
        for limited in [
            "Claude usage limit reached — try again after the limit resets.",
            "Claude 5-hour limit reached — the turn was blocked. Try again after it resets.",
            "You've hit your usage limit. Upgrade to Pro or try again later.",
            "429 Too Many Requests",
        ] {
            assert_eq!(
                provider_problem(limited),
                Some(ProviderProblem::LimitReached),
                "{limited}"
            );
        }
        for other in [
            "Claude is overloaded right now — try again shortly.",
            "The selected model isn't available.",
            "You're out of credits. Add credits to keep going.",
            "Harness exited with status 1",
            "Listening on port 4012",
        ] {
            assert_eq!(provider_problem(other), None, "{other}");
        }
    }

    #[test]
    fn a_used_up_subscription_is_told_from_everything_else() {
        for used_up in [
            "Claude usage limit reached — try again after the limit resets.",
            "Claude 5-hour limit reached — the turn was blocked. Try again after it resets.",
            "Claude weekly (Opus) limit reached — the turn was blocked. Try again after it resets.",
            "You've hit your Fable limit · resets Oct 9, 2am",
            "API Error: 429 rate_limit_error (resets 3pm)",
            "Codex usage limit reached — it resets in 2h 5m.",
            "Codex usage limit reached. You've hit your usage limit.",
            "You're out of credits. Add credits to keep going.",
        ] {
            assert!(out_of_quota(used_up), "{used_up}");
        }
        for other in [
            "Codex rate limit reached — it resets in 1m.",
            "The Claude API is rate limited — still retrying (attempt 3 of 10).",
            "429 Too Many Requests",
            "Claude is overloaded right now — try again shortly.",
            "The conversation no longer fits the model's context window. Run /compact or start a new chat.",
            "Codex isn't signed in. Sign in with ChatGPT or add an OpenAI API key in Settings → Providers, then send again.",
            "The reply hit the maximum output length.",
            "Harness exited with status 1",
        ] {
            assert!(!out_of_quota(other), "{other}");
        }
    }
}
