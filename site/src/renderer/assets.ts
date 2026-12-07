// The shell assets every rendered article links (ADR 0010, section 1): fixed names, because pages stored in R2 outlive
// the deploy that built them, so a hashed name would 404 after the next deploy. The site build writes both files
// under these names (shellAssets in astro.config.mjs; tests/integration/shell-assets.test.ts checks it did). They live
// in /shell/, not /_astro/, because /_astro/* is immutable for a year and a fixed name must revalidate. Old pages and
// the current island script stay compatible because the client hydrates an island only inside an article of the same
// RENDERER_VERSION (islands/hydrate.ts).
//
// The font preloads are the ones every site page carries (layouts/StaticPage.astro, views/Shell.astro and the fixture
// layout read this list): the faces the first screen sets, so the swap from the fallback stack does not move the page
// (fixture sign-off FP-12): Literata for the wordmark and headline, Fira Sans 600 for fly titles and figures, and Fira
// Sans 500 for the masthead's links, which otherwise wrap to a second row at 600px until it arrives (FP-17).
// site/public/fonts/ keeps fixed names too, so a stored page's preload never points at a file a later deploy renamed.
export const SHELL_ASSETS: { stylesheets: string[]; script: string; preloadFonts: string[] } = {
  stylesheets: ["/shell/site.css"],
  script: "/shell/islands.js",
  preloadFonts: [
    "/fonts/literata-latin-opsz-normal.woff2",
    "/fonts/fira-sans-latin-600-normal.woff2",
    "/fonts/fira-sans-latin-500-normal.woff2",
  ],
};

/** What /shell/* is served with: five minutes at most, then revalidated (the fixed names change on every deploy). */
export const SHELL_CACHE_CONTROL = "public, max-age=300, must-revalidate";
