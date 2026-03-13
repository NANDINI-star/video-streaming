<script>
  import '../app.css';
  import { page } from '$app/stores';
</script>

<nav>
  <div class="inner">
    <a href="/" class="brand">stream<span>vault</span></a>

    <!-- Show "Upload" link when not on the home page -->
    {#if $page.url.pathname !== '/'}
      <a href="/" class="btn btn-ghost">↑ Upload</a>
    {/if}
  </div>
</nav>

<main class="container" style="padding-top: 2.5rem; padding-bottom: 3rem;">
  <slot />
</main>
