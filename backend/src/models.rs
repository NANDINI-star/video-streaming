use serde::{Deserialize, Serialize};

/// Mirrors the `videos` table row.
///
/// `sqlx::FromRow` lets sqlx automatically map a database row to this struct.
/// `Serialize` lets axum serialize it to JSON in responses.
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Video {
    pub id: String,
    pub original_filename: String,
    /// One of: "processing" | "ready" | "failed"
    pub status: String,
    pub created_at: String,
}
