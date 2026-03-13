<script>
  import { onMount, onDestroy } from 'svelte';
  import Hls from 'hls.js';

  /** HLS playlist URL, e.g. /stream/{id}/playlist.m3u8 */
  export let src;

  let videoEl;
  let hls;
  let error = '';

  onMount(() => {
    if (!src) return;

    if (Hls.isSupported()) {
      // hls.js path: Chrome, Firefox, most browsers
      hls = new Hls({
        // Start loading immediately; don't wait for user interaction
        autoStartLoad: true,
        // Buffer 30 MB ahead — reasonable for a local/private service
        maxBufferSize: 30 * 1024 * 1024,
        // Enable a web worker for demuxing to avoid blocking the main thread
        enableWorker: true,
      });

      hls.loadSource(src);
      hls.attachMedia(videoEl);

      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        // Autoplay once the manifest is loaded
        videoEl.play().catch(() => {
          // Autoplay blocked by browser policy — user can press play manually
        });
      });

      hls.on(Hls.Events.ERROR, (_, data) => {
        if (data.fatal) {
          error = `Playback error: ${data.details}`;
        }
      });
    } else if (videoEl.canPlayType('application/vnd.apple.mpegurl')) {
      // Safari has native HLS support — just set the src directly
      videoEl.src = src;
      videoEl.play().catch(() => {});
    } else {
      error = 'Your browser does not support HLS video playback.';
    }
  });

  onDestroy(() => {
    // Always clean up the hls.js instance to prevent memory leaks
    if (hls) {
      hls.destroy();
    }
  });
</script>

{#if error}
  <div class="player-error">
    <p>{error}</p>
  </div>
{/if}

<!-- svelte-ignore a11y-media-has-caption -->
<video
  bind:this={videoEl}
  controls
  playsinline
  class="video-el"
  class:hidden={!!error}
></video>

<style>
  .video-el {
    width: 100%;
    max-height: 70vh;
    background: #000;
    border-radius: 10px;
    display: block;
  }

  .video-el.hidden {
    display: none;
  }

  .player-error {
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.3);
    border-radius: 10px;
    padding: 1rem;
    color: #f87171;
    font-size: 0.875rem;
  }
</style>
