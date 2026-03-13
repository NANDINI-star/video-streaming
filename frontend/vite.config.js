import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [sveltekit()],

  server: {
    port: 5173,
    // Proxy /api and /stream requests to the Rust backend during development.
    // Without this, the browser would get CORS errors when fetching from a different port.
    proxy: {
      '/api': 'http://localhost:3001',
      '/stream': 'http://localhost:3001',
    },
  },
});
