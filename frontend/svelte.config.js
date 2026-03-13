import adapter from '@sveltejs/adapter-static';

/** @type {import('@sveltejs/kit').Config} */
const config = {
  kit: {
    // adapter-static builds pure HTML/CSS/JS with no server runtime.
    // fallback: 'index.html' enables SPA mode — the browser handles routing.
    adapter: adapter({
      fallback: 'index.html',
    }),
  },
};

export default config;
