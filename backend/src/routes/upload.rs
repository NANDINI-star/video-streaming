use axum::{
    extract::{Multipart, State},
    response::Json,
};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{error::ApiError, AppState};

/// Supported video file extensions. Checked against the uploaded filename.
const ALLOWED_EXTS: &[&str] = &["mp4", "mov", "avi", "mkv", "webm", "flv", "wmv", "m4v"];

/// Max upload size: 1 GB in bytes.
const MAX_BYTES: usize = 1_073_741_824;

/// POST /api/upload
///
/// Accepts a `multipart/form-data` request with a field named `video`.
///
/// ## What happens:
/// 1. Stream the file directly to disk (never fully buffered in memory)
/// 2. Insert a DB record with status = "processing"
/// 3. Spawn a background task to transcode via FFmpeg
/// 4. Return `{ id, watch_url, stream_url }` immediately
///
/// The response is intentionally fast: the client doesn't wait for transcoding.
/// It polls `/api/video/:id/status` to know when streaming is available.
pub async fn upload_video(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, ApiError> {
    // Iterate multipart fields looking for the "video" field.
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
    {
        if field.name() != Some("video") {
            continue;
        }

        // --- Validate filename and extension ---
        let filename = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| "upload.mp4".to_string());

        let ext = std::path::Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if !ALLOWED_EXTS.contains(&ext.as_str()) {
            return Err(ApiError::bad_request(format!(
                "Unsupported format '{}'. Supported: {}",
                ext,
                ALLOWED_EXTS.join(", ")
            )));
        }

        // --- Prepare storage directory ---
        // Each video gets its own UUID directory under ./storage/
        let video_id = Uuid::new_v4().to_string();
        let video_dir = state.storage_path.join(&video_id);

        tokio::fs::create_dir_all(&video_dir)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;

        let file_path = video_dir.join(format!("original.{}", ext));

        // --- Stream to disk ---
        // `field.chunk()` yields the next piece of the upload without buffering
        // the entire file. This is how we handle files up to 1 GB with low memory.
        let mut file = tokio::fs::File::create(&file_path)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;

        let mut total_bytes = 0usize;

        loop {
            match field
                .chunk()
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))?
            {
                Some(chunk) => {
                    total_bytes += chunk.len();

                    if total_bytes > MAX_BYTES {
                        // Clean up the partial file before returning the error
                        drop(file);
                        let _ = tokio::fs::remove_dir_all(&video_dir).await;
                        return Err(ApiError::bad_request("File exceeds 1 GB limit"));
                    }

                    file.write_all(&chunk)
                        .await
                        .map_err(|e| ApiError::internal(e.to_string()))?;
                }
                None => break, // upload complete
            }
        }

        file.flush()
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;

        tracing::info!(
            video_id,
            filename,
            bytes = total_bytes,
            "Upload saved to disk"
        );

        // --- Record in database ---
        crate::db::insert_video(&state.db, &video_id, &filename)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;

        // --- Spawn background transcoding ---
        // `tokio::spawn` creates a new async task that runs independently.
        // The upload response is sent before (and regardless of) transcoding finishing.
        let state_clone = Arc::clone(&state);
        let id_clone = video_id.clone();
        let ext_clone = ext.clone();

        tokio::spawn(async move {
            if let Err(e) = crate::transcoder::transcode(
                &state_clone.db,
                &state_clone.storage_path,
                &id_clone,
                &ext_clone,
            )
            .await
            {
                tracing::error!(video_id = %id_clone, "Transcoding failed: {:#}", e);
            }
        });

        // --- Respond immediately ---
        return Ok(Json(serde_json::json!({
            "id": video_id,
            "status": "processing",
            "watch_url": format!("/watch/{}", video_id),
            "stream_url": format!("/stream/{}/playlist.m3u8", video_id),
        })));
    }

    Err(ApiError::bad_request(
        "Request must include a 'video' field in multipart form data",
    ))
}
