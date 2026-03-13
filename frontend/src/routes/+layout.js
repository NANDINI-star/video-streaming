// Disable server-side rendering for the entire app.
// Since this is a static SPA served separately from the Rust backend,
// all rendering happens in the browser.
export const ssr = false;

// Disable prerendering — pages depend on dynamic API data at runtime.
export const prerender = false;
