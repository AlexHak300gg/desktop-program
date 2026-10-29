use thiserror::Error;

#[allow(dead_code)]
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Config error: {0}")]
    Config(String),
    #[error("Auth error: {0}")]
    Auth(String),
    #[error("API error: {0}")]
    Api(String),
    #[error("Not found")]
    NotFound,
    #[error("Unauthorized")]
    Unauthorized,
    #[error("WebSocket error: {0}")]
    Ws(String),
    #[error("Channel error: {0}")]
    Channel(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    /// Короткий текст для журнала UI.
    pub fn short(&self) -> String {
        self.to_string()
    }
}
