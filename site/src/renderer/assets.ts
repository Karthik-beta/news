// The shell assets every rendered article links (ADR 0010, section 1): fixed names, because pages stored in R2 outlive
// the deploy that built them, so a hashed name would 404 after the next deploy. The site build writes both files
// under these names (shellAssets in astro.config.mjs; tests/integration/shell-assets.test.ts checks it did). Old pages
// and the current island script stay compatible because the client hydrates an island only inside an article of the
// same RENDERER_VERSION (islands/hydrate.ts).
export const SHELL_ASSETS: { stylesheets: string[]; script: string } = {
  stylesheets: ["/_astro/site.css"],
  script: "/_astro/islands.js",
};
