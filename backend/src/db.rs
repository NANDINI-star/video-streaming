use sqlx::SqlitePool;

use crate::models::Video;

/// Insert a new video record with status "processing".
pub async fn insert_video(pool: &SqlitePool, id: &str, filename: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO videos (id, original_filename, status) VALUES (?, ?, 'processing')",
    )
    .bind(id)
    .bind(filename)
    .execute(pool)
    .await?;

    Ok(())
}

/// Fetch a single video by its UUID. Returns None if not found.
pub async fn get_video(pool: &SqlitePool, id: &str) -> sqlx::Result<Option<Video>> {
    // `query_as` maps the row into the `Video` struct via `FromRow`.
    sqlx::query_as::<_, Video>(
        "SELECT id, original_filename, status, created_at FROM videos WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Update a video's lifecycle status.
pub async fn update_status(pool: &SqlitePool, id: &str, status: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE videos SET status = ? WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;

    Ok(())
}
