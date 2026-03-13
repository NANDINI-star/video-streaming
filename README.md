# streamvault

Minimal private video streaming service. Upload a video anonymously, get a shareable link, start watching in seconds.

**Stack:** Rust (Axum) · SQLite · FFmpeg · SvelteKit · hls.js

---

## Prerequisites

| Tool  | Install |
|-------|---------|
| Rust  | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| FFmpeg | macOS: `brew install ffmpeg` · Ubuntu: `sudo apt install ffmpeg` |
| Node.js 18+ | https://nodejs.org |

---

## Quick Start

### 1. Backend

```bash
cd video-streaming/backend
cargo run
# Listening on http://0.0.0.0:3001
```

First run downloads and compiles all Rust dependencies (~1–2 min).
Subsequent runs are fast.

### 2. Frontend

```bash
cd video-streaming/frontend
npm install
npm run dev
# Open http://localhost:5173
```

---

## Project Structure

```
video-streaming/
├── ARCHITECTURE.md          ← Design decisions and data flow
├── backend/
│   ├── Cargo.toml
│   ├── migrations/
│   │   └── 0001_initial.sql
│   └── src/
│       ├── main.rs          ← Server setup
│       ├── error.rs         ← API error type
│       ├── models.rs        ← Video struct
│       ├── db.rs            ← Database queries
│       ├── transcoder.rs    ← FFmpeg subprocess
│       └── routes/
│           ├── upload.rs    ← POST /api/upload
│           └── stream.rs    ← GET /api/video/:id/status
│                            ← GET /stream/:id/:filename
└── frontend/
    └── src/
        ├── routes/
        │   ├── +page.svelte              ← Upload UI
        │   └── watch/[id]/+page.svelte   ← Player UI
        └── lib/
            └── VideoPlayer.svelte        ← hls.js wrapper
```

---

## API

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/api/upload` | Multipart upload (`video` field). Returns `{id, watch_url, stream_url}` |
| `GET`  | `/api/video/:id/status` | Returns `{status, playlist_ready, ...}` |
| `GET`  | `/stream/:id/playlist.m3u8` | HLS playlist |
| `GET`  | `/stream/:id/seg_NNN.ts` | HLS segment |

---

## How fast-to-stream works

1. Upload completes → server responds immediately with `{id}`
2. FFmpeg starts encoding in the background with `-preset ultrafast`
3. Every 4 seconds, FFmpeg writes a new `.ts` segment and updates `playlist.m3u8`
4. Frontend polls `/api/video/:id/status` every 2s
5. As soon as `playlist_ready: true` (after the first segment), the player loads
6. The viewer starts watching while the rest of the video is still encoding

For a typical 10-minute video (1 GB), the first segment is available in **5–15 seconds**.

---

## Development notes

- Storage: `backend/storage/` — one subdirectory per video UUID
- Database: `backend/videos.db` — auto-created on first run
- Logs: set `RUST_LOG=debug` for verbose output
- The Vite dev server proxies `/api` and `/stream` to `localhost:3001`
