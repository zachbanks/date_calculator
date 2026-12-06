//! Errors returned by every [`super::App`] operation.

use crate::store::StoreError;
use datekit_core::quick_add::QuickAddError;
use serde::Serialize;

/// A failed operation: a stable machine-readable code and a message
/// for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>) -> AppError {
        AppError {
            code,
            message: message.into(),
        }
    }

    pub fn not_found(what: &str) -> AppError {
        AppError::new("not_found", format!("{what} not found"))
    }

    pub fn invalid(message: impl Into<String>) -> AppError {
        AppError::new("invalid_input", message)
    }

    /// The HTTP status for this error, the same for the API and pages.
    pub fn status(&self) -> axum::http::StatusCode {
        use axum::http::StatusCode;
        match self.code {
            "not_found" => StatusCode::NOT_FOUND,
            "unauthorized" => StatusCode::UNAUTHORIZED,
            "conflict" => StatusCode::CONFLICT,
            "internal" => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl From<StoreError> for AppError {
    fn from(e: StoreError) -> Self {
        tracing::error!("{e}");
        AppError::new("internal", "internal error; see the server log")
    }
}

impl From<QuickAddError> for AppError {
    fn from(e: QuickAddError) -> Self {
        let code = match e {
            QuickAddError::NoTitle => "missing_title",
            QuickAddError::NoDate(_) | QuickAddError::BadDate { .. } => "invalid_date",
            QuickAddError::BadOffsets(_) => "invalid_offsets",
            QuickAddError::BadTemplate => "invalid_template",
        };
        AppError::new(code, e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
