//! Error type shared by the core. API failures keep the Bilibili business code so
//! callers can apply the same fallbacks as the C# client (-101, -403, -412, ...).

/// Core result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// Unified error type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Transport failure (C# returns code -1).
    #[error("网络请求失败: {0}")]
    Network(String),

    /// Response body was not JSON (C# returns code -2 for HTML risk pages).
    #[error("响应解析失败: {0}")]
    Parse(String),

    /// WBI keys could not be obtained (C# returns code -400).
    #[error("WBI 密钥获取失败")]
    WbiKeyUnavailable,

    /// Bilibili returned a non-zero `code`.
    #[error("{message} (code {code})")]
    Api { code: i32, message: String },

    /// Local I/O failure.
    #[error("IO 错误: {0}")]
    Io(String),

    /// Caller supplied invalid input.
    #[error("输入无效: {0}")]
    InvalidInput(String),
}

impl Error {
    /// Bilibili business code, or the synthetic code used by the C# client.
    pub fn code(&self) -> i32 {
        match self {
            Error::Network(_) => -1,
            Error::Parse(_) => -2,
            Error::WbiKeyUnavailable => -400,
            Error::Api { code, .. } => *code,
            Error::Io(_) | Error::InvalidInput(_) => -999,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
