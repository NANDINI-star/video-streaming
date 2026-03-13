# Private Video Streaming Service — System Design

---

## 1. Requirements

### Functional
- Anonymous video upload (up to 1 GB, common formats: MP4, MOV, MKV, WebM, AVI)
- Shareable link returned to the uploader immediately after upload
- Recipients stream the video in a browser via the shareable link
- No account or login required

### Non-Functional
- **Fast time-to-stream**: minimise the time from upload complete → first frame playing in a browser. This is the primary optimisation axis.
- **Low operational overhead**: single-machine deployment, no external services
- **Maintainability**: clear module boundaries, each service has one responsibility

---

## 2. Business Flow

### Upload Flow
```
User                       Browser (Upload UI)         Backend
 │                                │                       │
 │── drops/selects video ────────▶│                       │
 │                                │── POST /api/upload ──▶│
 │                                │   (streams file)      │── save to disk
 │                                │                       │── insert DB row
 │                                │                       │── spawn FFmpeg task
 │                                │◀── { id, watch_url } ─│   (background)
 │◀── "Processing... here's       │                       │
 │     your link" ───────────────│                       │
 │                                │── poll /status ──────▶│
 │                                │◀── playlist_ready: true│ (after ~4s)
 │                                │                       │
 │── shares link ─────────────────────────────────────────────────────────▶
```

### Viewing Flow
```
Recipient                  Browser (Player UI)         Backend
 │                                │                       │
 │── opens share link ───────────▶│                       │
 │                                │── GET /status ───────▶│── check DB + disk
 │                                │◀── playlist_ready:true│
 │                                │── GET /playlist.m3u8 ─▶│── serve file
 │                                │── GET /seg_000.ts ────▶│── serve file
 │◀── video plays ────────────────│                       │
 │                                │── GET /seg_001.ts ────▶│  (FFmpeg may still
 │                                │── GET /seg_002.ts ────▶│   be encoding here)
```

---

## 3. Domain Design

The system is decomposed into four logical services. In this implementation they live as modules inside a single Rust process — the boundaries are logical, not networked. This is the right call at this scale; the separation makes it straightforward to extract services independently if needed.

---

### 3.1 Upload Service
**Responsibility:** Accept a raw video file from the client, validate it, persist it to disk, and hand off to the Preprocessing Service.

**What it does:**
- Validates file extension against an allowlist
- Generates a UUID v4 as the video's permanent identity
- Streams the file to disk chunk-by-chunk (never fully buffers in memory — critical for 1 GB files)
- Writes a `processing` record to the database
- Spawns the Preprocessing Service as a background task
- Returns `{ id, watch_url }` to the client immediately — decoupled from transcoding

**Key boundary:** the Upload Service's job ends when the raw file is on disk and the background task is spawned. It does not wait for encoding.

---

### 3.2 Preprocessing Service (Transcoder)
**Responsibility:** Convert the raw video into a format optimised for low-latency browser streaming.

**What it does:**
- Invokes FFmpeg as a subprocess
- Transcodes to H.264/AAC (universal browser codec support)
- Outputs HLS (HTTP Live Streaming) — a segmented format designed for progressive playback
- Writes encoded segments to disk as they complete
- Updates the database status to `ready` (success) or `failed` (error)

**Output structure per video:**
```
storage/{id}/
├── original.{ext}     ← raw upload, kept as re-transcode source
├── playlist.m3u8      ← HLS manifest, rewritten after every segment
├── seg_000.ts         ← first 4s of video (available seconds after upload)
├── seg_001.ts
└── ...
```

**Fast time-to-stream mechanisms** (in order of impact):

| Mechanism | How | Effect |
|-----------|-----|--------|
| `-hls_playlist_type event` | FFmpeg rewrites `playlist.m3u8` after each segment instead of at the end | Player can start after the first segment exists — not after full encoding |
| `-hls_time 4` | Each segment covers 4 seconds of video | First segment available ~seconds after encoding starts |
| `-preset ultrafast` | Fastest possible H.264 encoding | Those first 4 seconds are encoded as quickly as hardware allows |
| Background task | Transcoding runs in `tokio::spawn`, decoupled from the HTTP response | Upload response is instant; encoding doesn't block the client |

**Combined effect:**
```
t=0s   Upload finishes. Client receives watch URL immediately.
t=~4s  FFmpeg writes seg_000.ts and updates playlist.m3u8.
t=~5s  Frontend detects playlist_ready. hls.js loads manifest.
       First frame plays. FFmpeg is still encoding the rest.
t=Ns   Encoding completes. Full video available.
```

---

### 3.3 Streaming Service
**Responsibility:** Serve HLS manifests and segments to browser video players.

**What it does:**
- Resolves the video ID in the URL to a file path on disk
- Sets the correct MIME types required by HLS players:
  - `.m3u8` → `application/vnd.apple.mpegurl`
  - `.ts` → `video/MP2T`
- Streams file bytes directly to the response without loading them into memory
- Validates filenames to prevent path traversal attacks

**Access control:** the UUID in the URL *is* the access token. 122 bits of entropy makes it unguessable. No authentication layer is needed.

---

### 3.4 Metadata Service
**Responsibility:** Track the lifecycle state of each video and expose it to clients for polling.

**What it does:**
- Records video state in SQLite (`processing` → `ready` / `failed`)
- Exposes a status endpoint that the frontend polls every 2 seconds
- Reports `playlist_ready: true` as soon as `playlist.m3u8` exists on disk — this fires before `status = 'ready'`, enabling playback to start while encoding is still running
- On server startup: reconciles any `processing` videos with no playlist on disk (crash recovery) and re-spawns their encoding

---

## 4. System Architecture

```
┌──────────────────────────────────────────────────────────────────┐
│                            Browser                               │
│   ┌───────────────────┐               ┌──────────────────────┐  │
│   │    Upload UI      │               │      Player UI       │  │
│   │    (Svelte)       │               │  (SvelteKit + hls.js)│  │
│   └────────┬──────────┘               └──────────┬───────────┘  │
└────────────┼─────────────────────────────────────┼──────────────┘
             │ POST /api/upload                     │ GET /stream/:id/playlist.m3u8
             │ multipart/form-data                  │ GET /stream/:id/seg_NNN.ts
             │                                      │ GET /api/video/:id/status
             ▼                                      ▼
┌──────────────────────────────────────────────────────────────────┐
│                       Axum HTTP Server                           │
│                                                                  │
│  ┌─────────────────┐  ┌──────────────────┐  ┌────────────────┐  │
│  │ Upload Service  │  │ Metadata Service │  │Streaming Svc   │  │
│  │                 │  │                  │  │                │  │
│  │ • validate ext  │  │ • GET /status    │  │ • serve .m3u8  │  │
│  │ • stream→disk   │  │ • playlist_ready │  │ • serve .ts    │  │
│  │ • insert DB     │  │ • crash recovery │  │ • path safety  │  │
│  │ • spawn encoder │  │                  │  │ • MIME types   │  │
│  └────────┬────────┘  └──────────────────┘  └────────────────┘  │
│           │                                                      │
│           │ tokio::spawn (non-blocking)                         │
│           ▼                                                      │
│  ┌────────────────────────────────────────────┐                 │
│  │           Preprocessing Service            │                 │
│  │                                            │                 │
│  │  FFmpeg subprocess                         │                 │
│  │    -preset ultrafast                       │                 │
│  │    -hls_playlist_type event                │                 │
│  │    -hls_time 4                             │                 │
│  │                                            │                 │
│  │  original.mp4 → seg_000.ts → seg_001.ts → │                 │
│  │                 playlist.m3u8 (live)        │                 │
│  └────────────────────────────────────────────┘                 │
└────────────────────────┬─────────────────────────────────────────┘
                         │
             ┌───────────┴────────────┐
             │                        │
        ┌────▼─────┐           ┌──────▼──────┐
        │  SQLite  │           │  Filesystem │
        │          │           │             │
        │ videos   │           │  storage/   │
        │  table   │           │    {id}/    │
        └──────────┘           └─────────────┘
```

---

## 5. Database Design

### Schema

```sql
CREATE TABLE videos (
    id                TEXT     PRIMARY KEY,
    original_filename TEXT     NOT NULL,
    status            TEXT     NOT NULL DEFAULT 'processing'
                               CHECK (status IN ('processing', 'ready', 'failed')),
    created_at        DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
```

### Column Rationale

| Column | Type | Rationale |
|--------|------|-----------|
| `id` | `TEXT` (UUID v4) | Identity and access token in one. 122 bits of entropy — the unguessable URL is the access control. Stored as text: portable, readable, no binary handling. |
| `original_filename` | `TEXT` | Display only. The actual storage path is always derived from `id` — never from this field. Prevents any path injection via filename. |
| `status` | `TEXT` | Lifecycle state. `CHECK` constraint enforces valid values at the database level, not just in application code — a bug writing an invalid status gets a hard error, not silent corruption. |
| `created_at` | `DATETIME` | Set once at insert, never updated. Provides an audit trail and a basis for TTL-based cleanup if added later. |

### Status State Machine

```
   upload received
         │
         ▼
   "processing" ──── FFmpeg exits 0 ──────▶ "ready"
         │
         └──── FFmpeg fails / not found ──▶ "failed"
```

Transitions happen in exactly two places in the codebase — both in `transcoder.rs` — making the lifecycle easy to audit.

### Database + Filesystem as Co-owners of State

The database owns **metadata**. The filesystem owns **content**. They are kept in sync by a contract:

> `status = 'ready'` always means `playlist.m3u8` exists on disk.

The startup recovery routine enforces this: on launch, any `processing` video with no playlist on disk has its transcoding re-spawned automatically.

### Why one table?

The service has one entity: a video. There are no users, sessions, or playlists. A second table would add joins with no benefit. Future additions (access tokens, expiry, tags) would each get their own table rather than expanding this one.

### Configuration: WAL Mode

```sql
PRAGMA journal_mode = WAL;
```

Write-Ahead Logging allows concurrent reads during a write. Without it, a DB write (e.g. status update at end of encoding) would block all reads (e.g. active status polls). Applied at connection time, not inside a migration transaction.

---

## 6. API Design

### POST `/api/upload`
Accept a raw video file. Return a watch URL immediately — transcoding happens in the background.

**Request**
```
Content-Type: multipart/form-data
Field name:   video
Max size:     1 GB
```

**Response 200**
```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "status": "processing",
  "watch_url": "/watch/550e8400-e29b-41d4-a716-446655440000",
  "stream_url": "/stream/550e8400-.../playlist.m3u8"
}
```

**Error responses**

| Status | Condition |
|--------|-----------|
| `400` | Unsupported file format, or file exceeds 1 GB |
| `500` | Disk write failure |

---

### GET `/api/video/:id/status`
Poll the lifecycle state of a video. The frontend calls this every 2 seconds after upload.

**Response 200**
```json
{
  "id": "550e8400-...",
  "status": "processing",
  "playlist_ready": true,
  "original_filename": "vacation.mp4",
  "created_at": "2024-01-01T12:00:00"
}
```

`playlist_ready` is `true` as soon as `playlist.m3u8` exists on disk — which happens after the first segment is encoded (~4 seconds). The player starts loading at this point, before `status` becomes `"ready"`. This is what enables fast time-to-stream.

**Error responses**

| Status | Condition |
|--------|-----------|
| `404` | Video ID not found |

---

### GET `/stream/:id/:filename`
Serve an HLS manifest or segment file. Called directly by hls.js — not by application code.

**Examples**
```
GET /stream/550e8400-.../playlist.m3u8
GET /stream/550e8400-.../seg_000.ts
GET /stream/550e8400-.../seg_001.ts
```

**Response headers**

| File | Content-Type |
|------|-------------|
| `.m3u8` | `application/vnd.apple.mpegurl` |
| `.ts` | `video/MP2T` |

**Security:** filenames containing `/`, `\`, or `..` are rejected with `400` to prevent path traversal.

**Error responses**

| Status | Condition |
|--------|-----------|
| `400` | Invalid filename (path traversal attempt) |
| `404` | File not yet encoded or ID not found |

---

## 7. Tradeoffs

| Decision | We gain | We lose |
|----------|---------|---------|
| `ultrafast` FFmpeg preset | First segment encoded ~8× faster than `medium` | Output files are ~40% larger |
| Single quality level | Fast encoding, simple code | No adaptive bitrate for slow connections |
| Local filesystem for storage | Zero ops complexity | Cannot scale horizontally across machines |
| SQLite | No database server to operate | Not suitable for high write concurrency |
| UUID as access token | No authentication layer | Revocation requires deleting the video |
| Anonymous upload | Zero friction, no account needed | No per-user management or quotas |

---

## 8. What Would Change at Scale

| Concern | Current design | At scale |
|---------|---------------|----------|
| File storage | Local filesystem | S3-compatible object store |
| Transcoding | In-process FFmpeg, single quality | Worker queue + parallel encodes (360p → 720p → 1080p) |
| Database | SQLite | PostgreSQL |
| Access control | UUID obscurity | Signed expiring URLs |
| Encoding start | After full upload | Pipe upload stream directly into FFmpeg stdin |
