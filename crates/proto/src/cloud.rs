use serde::{Deserialize, Serialize};

pub const CLOUD_PLATFORM: &str = "cloud";

pub const CLOUD_DEVICE_PREFIX: &str = "cloud-";

pub fn is_cloud_device(device_id: &str, platform: &str) -> bool {
    platform == CLOUD_PLATFORM || device_id.starts_with(CLOUD_DEVICE_PREFIX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VaultProvider {
    Codex,
    Claude,
    Github,
    AnthropicKey,
    OpenaiKey,
    OpenrouterKey,
    GeminiKey,
    XaiKey,
    DeepseekKey,
    AiGatewayKey,
    MetaKey,
    CursorKey,
    Copilot,
    Devin,
    Grok,
    XaiOauth,
    Nous,
    Antigravity,
    Muse,
}

impl VaultProvider {
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }

    pub const ALL: [VaultProvider; 19] = [
        VaultProvider::Codex,
        VaultProvider::Claude,
        VaultProvider::Github,
        VaultProvider::AnthropicKey,
        VaultProvider::OpenaiKey,
        VaultProvider::OpenrouterKey,
        VaultProvider::GeminiKey,
        VaultProvider::XaiKey,
        VaultProvider::DeepseekKey,
        VaultProvider::AiGatewayKey,
        VaultProvider::MetaKey,
        VaultProvider::CursorKey,
        VaultProvider::Copilot,
        VaultProvider::Devin,
        VaultProvider::Grok,
        VaultProvider::XaiOauth,
        VaultProvider::Nous,
        VaultProvider::Antigravity,
        VaultProvider::Muse,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            VaultProvider::Codex => "codex",
            VaultProvider::Claude => "claude",
            VaultProvider::Github => "github",
            VaultProvider::AnthropicKey => "anthropic-key",
            VaultProvider::OpenaiKey => "openai-key",
            VaultProvider::OpenrouterKey => "openrouter-key",
            VaultProvider::GeminiKey => "gemini-key",
            VaultProvider::XaiKey => "xai-key",
            VaultProvider::DeepseekKey => "deepseek-key",
            VaultProvider::AiGatewayKey => "ai-gateway-key",
            VaultProvider::MetaKey => "meta-key",
            VaultProvider::CursorKey => "cursor-key",
            VaultProvider::Copilot => "copilot",
            VaultProvider::Devin => "devin",
            VaultProvider::Grok => "grok",
            VaultProvider::XaiOauth => "xai-oauth",
            VaultProvider::Nous => "nous",
            VaultProvider::Antigravity => "antigravity",
            VaultProvider::Muse => "muse",
        }
    }

    pub fn is_api_key(self) -> bool {
        self.as_str().ends_with("-key")
    }

    pub fn key_vendor(self) -> Option<&'static str> {
        Some(match self {
            VaultProvider::AnthropicKey => "Anthropic",
            VaultProvider::OpenaiKey => "OpenAI",
            VaultProvider::OpenrouterKey => "OpenRouter",
            VaultProvider::GeminiKey => "Google Gemini",
            VaultProvider::XaiKey => "xAI",
            VaultProvider::DeepseekKey => "DeepSeek",
            VaultProvider::AiGatewayKey => "Vercel AI Gateway",
            VaultProvider::MetaKey => "Meta",
            VaultProvider::CursorKey => "Cursor",
            _ => return None,
        })
    }

    pub fn login_it_replaces(self) -> Option<VaultProvider> {
        match self {
            VaultProvider::AnthropicKey => Some(VaultProvider::Claude),
            VaultProvider::OpenaiKey => Some(VaultProvider::Codex),
            VaultProvider::XaiKey => Some(VaultProvider::Grok),
            VaultProvider::GeminiKey => Some(VaultProvider::Antigravity),
            VaultProvider::MetaKey => Some(VaultProvider::Muse),
            _ => None,
        }
    }
}
