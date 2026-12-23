use async_trait::async_trait;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    #[error("signed out")]
    SignedOut,
    #[error("access token temporarily unavailable: {0}")]
    TemporarilyUnavailable(String),
}

impl From<TokenError> for zeron_sync::SyncError {
    fn from(error: TokenError) -> Self {
        match error {
            TokenError::SignedOut => Self::Auth("signed out".into()),
            TokenError::TemporarilyUnavailable(reason) => Self::TemporarilyUnavailable(reason),
        }
    }
}

#[async_trait]
pub trait TokenSource: Send + Sync + 'static {
    async fn token(&self) -> Result<String, TokenError>;

    fn subscribe(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
        None
    }
}

pub struct StaticToken(pub String);

#[async_trait]
impl TokenSource for StaticToken {
    async fn token(&self) -> Result<String, TokenError> {
        Ok(self.0.clone())
    }
}
