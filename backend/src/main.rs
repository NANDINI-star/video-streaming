use axum::{
    extract::DefaultBodyLimit,
    http::Method,
    routing::{get, post},
    Router,
};
use std::{path::PathBuf, sync::Arc};
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod db;
mod error;
mod models;
mod routes;
mod transcoder;

/// Shared state injected into every route handler via `State<Arc<AppState>>`.
///
/// `Arc` (Atomic Reference Counted) lets us cheaply clone the state for
/// each request without copying the actual data. The pool and path are
/// immutable after startup, so no locking is needed.
#[derive(Clone)]
pub struct AppState {
    /// SQLite connection pool — sqlx handles async pooling internally.
    pub db: sqlx::SqlitePool,
    /// Root directory where uploaded and transcoded files are stored.
    pub storage_path: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize the tracing subscriber. Controls log output.
    // Set RUST_LOG=debug for verbose output, RUST_LOG=info for normal.
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::new(
                std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()),
            ),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Ensure the storage directory exists. `create_dir_all` is idempotent.
    let storage_path = PathBuf::from("./storage");
    tokio::fs::create_dir_all(&storage_path).await?;
    tracing::info!("Storage path: {}", storage_path.display());

    // Connect to SQLite. `?mode=rwc` creates the file if it doesn't exist.
    // `max_connections(5)` limits the pool size — SQLite works best with few writers.
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(5)
        .connect("sqlite:./videos.db?mode=rwc")
        .await?;

    // Enable WAL mode directly on the connection — must be outside a transaction.
    // sqlx migrations run inside a transaction, so this cannot go in the migration file.
    // WAL allows concurrent readers while a write is in progress (e.g. during upload).
    sqlx::query("PRAGMA journal_mode = WAL")
        .execute(&pool)
        .await?;

    // Run any pending migration files from ./migrations in version order.
    // sqlx tracks which migrations have been applied in a `_sqlx_migrations` table.
    sqlx::migrate!("./migrations").run(&pool).await?;
    tracing::info!("Database migrations applied");

    let state = Arc::new(AppState {
        db: pool,
        storage_path,
    });

    // Recovery: re-transcode any videos that were stuck in "processing" from a
    // previous run (e.g. FFmpeg was missing, server crashed mid-encode).
    recover_stuck_videos(Arc::clone(&state)).await;

    // CORS: during development the frontend (port 5173) and backend (port 3001)
    // are on different origins. `Any` allows all origins — tighten in production.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers(Any);

    let app = Router::new()
        // Upload a new video file
        .route("/api/upload", post(routes::upload::upload_video))
        // Poll transcoding status
        .route("/api/video/:id/status", get(routes::stream::video_status))
        // Serve HLS playlist + segments
        .route("/stream/:id/:filename", get(routes::stream::serve_hls))
        .with_state(Arc::clone(&state))
        // Axum's default body limit is 2 MB. Override to 1 GB for video uploads.
        .layer(DefaultBodyLimit::max(1_073_741_824))
        .layer(cors);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3001").await?;
    tracing::info!("Backend listening on http://0.0.0.0:3001");
    axum::serve(listener, app).await?;

    Ok(())
}

/// On startup, find videos stuck in "processing" with no playlist on disk and
/// re-spawn their transcoding tasks. This handles FFmpeg-was-missing or crash scenarios.
async fn recover_stuck_videos(state: Arc<AppState>) {
    let rows = sqlx::query_as::<_, crate::models::Video>(
        "SELECT id, original_filename, status, created_at FROM videos WHERE status = 'processing'",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    for video in rows {
        let playlist = state.storage_path.join(&video.id).join("playlist.m3u8");
        if playlist.exists() {
            // Playlist already exists — likely still encoding or finished but DB not updated.
            // Mark ready so it can be played.
            let _ = crate::db::update_status(&state.db, &video.id, "ready").await;
            continue;
        }

        // Find the original file to get its extension
        let dir = state.storage_path.join(&video.id);
        let ext = match find_original_ext(&dir).await {
            Some(e) => e,
            None => {
                tracing::warn!(id = %video.id, "No original file found, marking failed");
                let _ = crate::db::update_status(&state.db, &video.id, "failed").await;
                continue;
            }
        };

        tracing::info!(id = %video.id, "Recovering stuck video — re-spawning transcoder");
        let state_clone = Arc::clone(&state);
        let id = video.id.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::transcoder::transcode(&state_clone.db, &state_clone.storage_path, &id, &ext).await {
                tracing::error!(id = %id, "Recovery transcoding failed: {:#}", e);
            }
        });
    }
}

/// Scan a video's storage directory for `original.*` and return the extension.
async fn find_original_ext(dir: &std::path::Path) -> Option<String> {
    let mut entries = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("original.") {
            return name.splitn(2, '.').nth(1).map(|s| s.to_string());
        }
    }
    None
}
