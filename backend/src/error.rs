use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

/// A typed API error that Axum can convert directly into an HTTP response.
///
/// Route handlers return `Result<T, ApiError>`. When `Err(ApiError)` is returned,
/// Axum calls `into_response()` to produce the final HTTP response automatically.
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, msg)
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, msg)
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, msg)
    }
}

/// Converts ApiError into an HTTP response with a JSON body.
/// This is what allows `?` to propagate ApiError in route handlers.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            axum::Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}

/// Convenience: convert any anyhow error into a 500 response.
/// Logs the full error chain before converting.
impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        tracing::error!("Internal error: {:#}", e);
        Self::internal("An internal error occurred")
    }
}

/// Convenience: convert sqlx errors into 500 responses.
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("Database error: {}", e);
        Self::internal("Database error")
    }
}
