<script>
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import VideoPlayer from '$lib/VideoPlayer.svelte';

  // `$page.params.id` is the [id] segment from the URL
  $: videoId = $page.params.id;

  let status = null;     // null | 'processing' | 'ready' | 'failed'
  let playlistReady = false;
  let originalFilename = '';
  let copied = false;
  let notFound = false;

  // The HLS playlist URL served by the Rust backend
  $: streamUrl = `/stream/${videoId}/playlist.m3u8`;
  $: watchUrl = typeof window !== 'undefined'
    ? `${window.location.origin}/watch/${videoId}`
    : '';

  onMount(async () => {
    await checkStatus();
  });

  /**
   * Fetch video status from the backend.
   * If not yet ready, schedule another check in 2 seconds.
   */
  async function checkStatus() {
    try {
      const res = await fetch(`/api/video/${videoId}/status`);

      if (res.status === 404) {
        notFound = true;
        return;
      }

      const data = await res.json();
      status = data.status;
      playlistReady = data.playlist_ready;
      originalFilename = data.original_filename;

      // Start the player as soon as the first HLS segment is available —
      // this can be while FFmpeg is still encoding the rest of the video.
      if (!playlistReady && status !== 'failed') {
        setTimeout(checkStatus, 2000);
      }
    } catch {
      setTimeout(checkStatus, 3000);
    }
  }

  async function copyLink() {
    await navigator.clipboard.writeText(watchUrl);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
</script>

<svelte:head>
  <title>{originalFilename || 'Video'} — streamvault</title>
</svelte:head>

<!-- NOT FOUND ─────────────────────────────────────────────────────────── -->
{#if notFound}
  <div style="text-align: center; padding: 4rem 0;">
    <p style="font-size: 1.1rem; font-weight: 500; margin-bottom: 0.5rem;">
      Video not found
    </p>
    <p class="text-muted" style="margin-bottom: 1.5rem; font-size: 0.875rem;">
      This link may be invalid or the video may have been removed.
    </p>
    <a href="/" class="btn btn-primary">Upload a video</a>
  </div>

<!-- LOADING (initial fetch hasn't returned yet) ──────────────────────── -->
{:else if status === null}
  <div style="display: flex; align-items: center; gap: 0.75rem; padding: 2rem 0;">
    <div class="spinner"></div>
    <span class="text-muted">Loading…</span>
  </div>

<!-- FAILED ───────────────────────────────────────────────────────────── -->
{:else if status === 'failed'}
  <div class="card" style="max-width: 520px;">
    <p style="color: var(--error); font-weight: 500; margin-bottom: 0.5rem;">
      Processing failed
    </p>
    <p class="text-muted" style="font-size: 0.875rem;">
      The video could not be processed. Please try uploading again.
    </p>
  </div>

<!-- PROCESSING: not ready yet ────────────────────────────────────────── -->
{:else if !playlistReady}
  <div class="card" style="max-width: 560px;">
    <div style="display: flex; align-items: center; gap: 0.75rem; margin-bottom: 1.25rem;">
      <div class="spinner"></div>
      <div>
        <p style="font-weight: 500;">Preparing video…</p>
        <p class="text-muted" style="font-size: 0.8rem;">
          Should be ready in a few seconds
        </p>
      </div>
    </div>

    {#if originalFilename}
      <p style="font-size: 0.8rem; margin-bottom: 1rem;">
        <span class="text-muted">File:</span>
        <span class="monospace">{originalFilename}</span>
      </p>
    {/if}

    <div style="margin-top: 0.75rem;">
      <p style="font-size: 0.8rem; color: var(--text-muted); margin-bottom: 0.4rem;">
        Share this link:
      </p>
      <div class="link-row">
        <span class="monospace link-text">{watchUrl}</span>
        <button class="btn btn-ghost" on:click={copyLink}>
          {copied ? '✓ Copied' : 'Copy'}
        </button>
      </div>
    </div>
  </div>

<!-- READY: show player ────────────────────────────────────────────────── -->
{:else}
  <div style="max-width: 720px;">
    <!-- Player -->
    <VideoPlayer src={streamUrl} />

    <!-- Metadata + share row -->
    <div
      style="
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: wrap;
        gap: 0.75rem;
        margin-top: 1rem;
      "
    >
      <div>
        {#if originalFilename}
          <p style="font-size: 0.875rem; font-weight: 500;">{originalFilename}</p>
        {/if}
        <span
          class="badge"
          class:badge-ready={status === 'ready'}
          class:badge-processing={status === 'processing'}
        >
          {status === 'ready' ? '● Ready' : '● Streaming live…'}
        </span>
      </div>

      <!-- Share link -->
      <div class="link-row" style="flex: 1; max-width: 380px; min-width: 0;">
        <span class="monospace link-text">{watchUrl}</span>
        <button class="btn btn-ghost" style="white-space: nowrap;" on:click={copyLink}>
          {copied ? '✓ Copied' : 'Copy link'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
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
    font-size: 0.78rem;
  }
</style>
