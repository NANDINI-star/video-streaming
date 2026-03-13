use std::path::Path;

use sqlx::SqlitePool;
use tokio::process::Command;

/// Transcodes a raw uploaded video into HLS format using FFmpeg.
///
/// This function is designed to run in the background (via `tokio::spawn`) so
/// the upload response is sent immediately without waiting for encoding to finish.
///
/// ## Why these FFmpeg flags?
///
/// | Flag                           | Reason                                                    |
/// |--------------------------------|-----------------------------------------------------------|
/// | `-preset ultrafast`            | Fastest encoding; a 1 GB file encodes in seconds, not minutes |
/// | `-crf 28`                      | Constant Rate Factor: quality 0–51, lower = better. 28 is good for web streaming |
/// | `-hls_time 4`                  | Each segment is ~4 seconds of video                      |
/// | `-hls_playlist_type event`     | Playlist is updated after each segment. Players start streaming before encoding finishes |
/// | `-hls_segment_filename`        | Explicit naming pattern for .ts files                    |
/// | `-y`                           | Overwrite output files without asking                    |
pub async fn transcode(
    db: &SqlitePool,
    storage_path: &Path,
    video_id: &str,
    ext: &str,
) -> anyhow::Result<()> {
    let video_dir = storage_path.join(video_id);
    let input = video_dir.join(format!("original.{}", ext));
    let playlist = video_dir.join("playlist.m3u8");
    let segments = video_dir.join("seg_%03d.ts"); // FFmpeg fills in 000, 001, ...

    tracing::info!(video_id, "FFmpeg transcoding started");

    // `tokio::process::Command` runs FFmpeg asynchronously without blocking
    // the Tokio runtime. The .await suspends this task until FFmpeg exits.
    let result = Command::new("ffmpeg")
        .args([
            "-i",
            input.to_str().unwrap(),
            // Video codec: H.264 is universally supported
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "28",
            // Audio codec: AAC is universally supported
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            // HLS settings
            "-hls_time",
            "4",
            "-hls_playlist_type",
            "event",
            "-hls_segment_filename",
            segments.to_str().unwrap(),
            "-y",
            playlist.to_str().unwrap(),
        ])
        .output()
        .await;

    // If FFmpeg binary is missing entirely, mark failed immediately instead of
    // leaving the video stuck in "processing" forever.
    let output = match result {
        Ok(o) => o,
        Err(e) => {
            tracing::error!(video_id, "Failed to launch FFmpeg (is it installed?): {}", e);
            crate::db::update_status(db, video_id, "failed").await?;
            anyhow::bail!("FFmpeg not found: {}", e);
        }
    };

    if output.status.success() {
        tracing::info!(video_id, "FFmpeg transcoding complete");
        crate::db::update_status(db, video_id, "ready").await?;
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::error!(video_id, %stderr, "FFmpeg transcoding failed");
        crate::db::update_status(db, video_id, "failed").await?;
        anyhow::bail!("FFmpeg exited with error");
    }

    Ok(())
}
