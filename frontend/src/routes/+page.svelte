<script>
  // State machine for the upload page:
  //   idle → uploading → processing → ready | failed

  let state = 'idle';    // 'idle' | 'uploading' | 'processing' | 'ready' | 'failed'
  let uploadProgress = 0; // 0–100 percent
  let errorMessage = '';
  let videoId = '';
  let watchUrl = '';
  let copied = false;

  // Drag-and-drop visual state
  let isDragging = false;

  // Hidden file input element
  let fileInput;

  // ─── Drag & drop handlers ────────────────────────────────────────────────
  function onDragOver(e) {
    e.preventDefault();
    isDragging = true;
  }

  function onDragLeave() {
    isDragging = false;
  }

  function onDrop(e) {
    e.preventDefault();
    isDragging = false;
    const file = e.dataTransfer?.files[0];
    if (file) startUpload(file);
  }

  function onFileSelected(e) {
    const file = e.target.files?.[0];
    if (file) startUpload(file);
  }

  // ─── Upload ──────────────────────────────────────────────────────────────

  async function startUpload(file) {
    state = 'uploading';
    uploadProgress = 0;
    errorMessage = '';

    // We use XMLHttpRequest instead of fetch so we can track upload progress.
    // fetch() doesn't expose upload progress natively.
    const formData = new FormData();
    formData.append('video', file);

    try {
      const data = await uploadWithProgress(formData);
      videoId = data.id;
      watchUrl = window.location.origin + data.watch_url;

      state = 'processing';
      pollStatus(videoId);
    } catch (err) {
      state = 'failed';
      errorMessage = err.message;
    }
  }

  /**
   * Upload using XMLHttpRequest to get progress events.
   * Returns a Promise that resolves with the parsed JSON response.
   */
  function uploadWithProgress(formData) {
    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();

      // Update progress bar as bytes are sent
      xhr.upload.addEventListener('progress', (e) => {
        if (e.lengthComputable) {
          uploadProgress = Math.round((e.loaded / e.total) * 100);
        }
      });

      xhr.addEventListener('load', () => {
        const data = JSON.parse(xhr.responseText);
        if (xhr.status >= 200 && xhr.status < 300) {
          resolve(data);
        } else {
          reject(new Error(data.error || 'Upload failed'));
        }
      });

      xhr.addEventListener('error', () => reject(new Error('Network error')));
      xhr.open('POST', '/api/upload');
      xhr.send(formData);
    });
  }

  // ─── Status polling ──────────────────────────────────────────────────────

  /**
   * Poll the status endpoint every 2 seconds.
   * Switches to 'ready' as soon as `playlist_ready` is true —
   * the user can start watching before encoding is 100% done.
   */
  async function pollStatus(id) {
    const res = await fetch(`/api/video/${id}/status`);
    const data = await res.json();

    if (data.playlist_ready || data.status === 'ready') {
      state = 'ready';
    } else if (data.status === 'failed') {
      state = 'failed';
      errorMessage = 'Video processing failed. Please try again.';
    } else {
      // Still processing — check again in 2 seconds
      setTimeout(() => pollStatus(id), 2000);
    }
  }

  // ─── Copy link ───────────────────────────────────────────────────────────

  async function copyLink() {
    await navigator.clipboard.writeText(watchUrl);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  function reset() {
    state = 'idle';
    uploadProgress = 0;
    errorMessage = '';
    videoId = '';
    watchUrl = '';
    copied = false;
    if (fileInput) fileInput.value = '';
  }
</script>

<svelte:head>
  <title>streamvault — Upload</title>
</svelte:head>

<!-- ── IDLE: drop zone ────────────────────────────────────────────────── -->
{#if state === 'idle'}
  <div style="max-width: 520px; margin: 0 auto; text-align: center;">
    <h1 style="font-size: 1.6rem; font-weight: 700; margin-bottom: 0.4rem;">
      Upload a video
    </h1>
    <p class="text-muted" style="margin-bottom: 2rem;">
      Share any video privately — no account needed
    </p>

    <!-- Drop zone -->
    <div
      class="drop-zone"
      class:dragging={isDragging}
      role="button"
      tabindex="0"
      on:dragover={onDragOver}
      on:dragleave={onDragLeave}
      on:drop={onDrop}
      on:click={() => fileInput.click()}
      on:keydown={(e) => e.key === 'Enter' && fileInput.click()}
    >
      <div class="drop-icon">↑</div>
      <p style="font-weight: 500; margin-bottom: 0.3rem;">
        Drop your video here or <span style="color: var(--accent)">browse</span>
      </p>
      <p class="text-muted" style="font-size: 0.8rem;">
        MP4 · MOV · MKV · WebM · AVI · up to 1 GB
      </p>
    </div>

    <input
      bind:this={fileInput}
      type="file"
      accept="video/mp4,video/quicktime,video/x-msvideo,video/x-matroska,video/webm,video/x-flv,video/x-ms-wmv,.mp4,.mov,.avi,.mkv,.webm,.flv,.wmv,.m4v"
      style="display: none;"
      on:change={onFileSelected}
    />
  </div>

<!-- ── UPLOADING ──────────────────────────────────────────────────────── -->
{:else if state === 'uploading'}
  <div class="card status-card">
    <p style="font-weight: 500; margin-bottom: 1rem;">Uploading…</p>
    <div class="progress-bar">
      <div class="progress-bar-fill" style="width: {uploadProgress}%"></div>
    </div>
    <p class="text-muted" style="font-size: 0.8rem; margin-top: 0.5rem;">
      {uploadProgress}%
    </p>
  </div>

<!-- ── PROCESSING ─────────────────────────────────────────────────────── -->
{:else if state === 'processing'}
  <div class="card status-card">
    <div style="display: flex; align-items: center; gap: 0.75rem; margin-bottom: 1.25rem;">
      <div class="spinner"></div>
      <div>
        <p style="font-weight: 500;">Preparing your video…</p>
        <p class="text-muted" style="font-size: 0.8rem;">This takes a few seconds</p>
      </div>
    </div>

    <div style="margin-bottom: 0.5rem;">
      <p style="font-size: 0.8rem; color: var(--text-muted); margin-bottom: 0.4rem;">
        Share link (will work once ready):
      </p>
      <div class="link-row">
        <span class="monospace link-text">{watchUrl}</span>
        <button class="btn btn-ghost" style="white-space: nowrap;" on:click={copyLink}>
          {copied ? '✓ Copied' : 'Copy'}
        </button>
      </div>
    </div>
  </div>

<!-- ── READY ──────────────────────────────────────────────────────────── -->
{:else if state === 'ready'}
  <div class="card status-card">
    <div style="display: flex; align-items: center; gap: 0.6rem; margin-bottom: 1.25rem;">
      <span style="font-size: 1.3rem;">✓</span>
      <div>
        <p style="font-weight: 600; color: var(--success);">Video is ready to stream</p>
      </div>
    </div>

    <div style="margin-bottom: 1.25rem;">
      <p style="font-size: 0.8rem; color: var(--text-muted); margin-bottom: 0.4rem;">
        Shareable link:
      </p>
      <div class="link-row">
        <span class="monospace link-text">{watchUrl}</span>
        <button class="btn btn-ghost" style="white-space: nowrap;" on:click={copyLink}>
          {copied ? '✓ Copied' : 'Copy'}
        </button>
      </div>
    </div>

    <div style="display: flex; gap: 0.75rem;">
      <a href={`/watch/${videoId}`} class="btn btn-primary">Watch now</a>
      <button class="btn btn-ghost" on:click={reset}>Upload another</button>
    </div>
  </div>

<!-- ── FAILED ─────────────────────────────────────────────────────────── -->
{:else if state === 'failed'}
  <div class="card status-card">
    <p style="color: var(--error); font-weight: 500; margin-bottom: 0.75rem;">
      Something went wrong
    </p>
    <p class="text-muted" style="margin-bottom: 1.25rem; font-size: 0.875rem;">
      {errorMessage}
    </p>
    <button class="btn btn-ghost" on:click={reset}>Try again</button>
  </div>
{/if}

<style>
  .drop-zone {
    border: 2px dashed var(--border);
    border-radius: 14px;
    padding: 3rem 2rem;
    cursor: pointer;
    transition: border-color 0.15s, background 0.15s;
    user-select: none;
  }

  .drop-zone:hover,
  .drop-zone.dragging {
    border-color: var(--accent);
    background: rgba(124, 58, 237, 0.04);
  }

  .drop-icon {
    font-size: 2.5rem;
    margin-bottom: 0.75rem;
    color: var(--text-muted);
  }

  .status-card {
    max-width: 520px;
    margin: 0 auto;
  }

  .link-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.5rem 0.75rem;
  }

  .link-text {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
  }
</style>
