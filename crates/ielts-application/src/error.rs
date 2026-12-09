use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<serde_json::Value>,
}

impl ApplicationError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
            context: None,
        }
    }

    pub fn from_model(code: &str, error: crate::ModelError) -> Self {
        match error.recovery {
            Some(recovery) => Self {
                code: recovery.code,
                message: recovery.message,
                retryable: recovery.retryable,
                context: recovery.context,
            },
            None => Self::new(code, error.message, error.retryable),
        }
    }

    pub fn into_envelope(self) -> ielts_domain::ErrorEnvelope {
        let mut envelope = ielts_domain::ErrorEnvelope::new(self.code, self.message, self.retryable);
        envelope.context = self.context;
        envelope
    }
}

impl std::fmt::Display for ApplicationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApplicationError {}
