use serde::Serialize;

/// The UI translates `code`; `detail` is shown after it when there is one.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Error {
    pub code: &'static str,
    pub detail: Option<String>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub const fn new(code: &'static str) -> Self {
        Self { code, detail: None }
    }
    pub fn with(code: &'static str, detail: impl std::fmt::Display) -> Self {
        Self { code, detail: Some(detail.to_string()) }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::with("io", e)
    }
}
impl From<tauri::Error> for Error {
    fn from(e: tauri::Error) -> Self {
        Self::with("internal", e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::with("internal", e)
    }
}
