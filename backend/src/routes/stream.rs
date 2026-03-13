use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Json, Response},
};
use std::sync::Arc;
use tokio_util::io::ReaderStream;

use crate::{error::ApiError, AppState};

/// GET /api/video/:id/status
///
/// Returns the current transcoding status for a video.
/// The frontend polls this endpoint to know when it can start playing.
///
/// Response includes `playlist_ready` — true as soon as FFmpeg has written
/// at least one segment. This can happen before `status` becomes "ready",
/// letting the player start while encoding is still in progress.
pub async fn video_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let video = crate::db::get_video(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("Video not found"))?;

    // Check if the HLS playlist file exists yet.
    // FFmpeg creates it after writing the first segment (~4 seconds into encoding).
    let playlist_ready = state
        .storage_path
        .join(&id)
        .join("playlist.m3u8")
        .exists();

    Ok(Json(serde_json::json!({
        "id": video.id,
        "status": video.status,
        "playlist_ready": playlist_ready,
        "original_filename": video.original_filename,
        "created_at": video.created_at,
    })))
}

/// GET /stream/:id/:filename
///
/// Serves HLS playlist (.m3u8) and segment (.ts) files for streaming.
///
/// We use a custom handler instead of tower-http's ServeDir to:
/// 1. Set correct Content-Type headers (HLS requires specific MIME types)
/// 2. Prevent path traversal attacks
/// 3. Stream the file without loading it into memory
pub async fn serve_hls(
    State(state): State<Arc<AppState>>,
    Path((id, filename)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    // Security: reject any attempt to escape the video's directory.
    // A malicious request like `/stream/../../etc/passwd` would be caught here.
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err(ApiError::bad_request("Invalid filename"));
    }

    let file_path = state.storage_path.join(&id).join(&filename);

    let file = tokio::fs::File::open(&file_path)
        .await
        .map_err(|_| ApiError::not_found(format!("'{}' not found", filename)))?;

    // Set the correct Content-Type for HLS files.
    // Browsers and HLS players are strict about these MIME types.
    let content_type = if filename.ends_with(".m3u8") {
        "application/vnd.apple.mpegurl"
    } else if filename.ends_with(".ts") {
        "video/MP2T"
    } else {
        "application/octet-stream"
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static(content_type),
    );
    // CORS header: allow hls.js (running on a different port) to fetch these files.
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );

    // `ReaderStream` converts an `AsyncRead` (the file) into a `Stream<Item = Bytes>`.
    // `Body::from_stream` wraps it as an HTTP body — zero-copy streaming, no heap allocation.
    let stream = ReaderStream::new(file);
    Ok((StatusCode::OK, headers, Body::from_stream(stream)).into_response())
}
