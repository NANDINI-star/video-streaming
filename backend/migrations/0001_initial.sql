CREATE TABLE IF NOT EXISTS videos (
    -- UUID v4 string, e.g. "550e8400-e29b-41d4-a716-446655440000"
    id                TEXT PRIMARY KEY,

    -- Original filename as provided by the uploader, e.g. "vacation.mp4"
    original_filename TEXT NOT NULL,

    -- Lifecycle: processing → ready (success) or failed (FFmpeg error)
    status            TEXT NOT NULL DEFAULT 'processing'
                      CHECK (status IN ('processing', 'ready', 'failed')),

    created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
