/**
 * The renderer version, recorded in every page (meta generator tag, the article's data-renderer attribute,
 * index.md front matter, chart JSON and the render result for meta.json). Bump it when rendered output changes
 * for the same page.oui and data.json, so pages on older versions can be found and re-rendered in batches
 * (Technical Design, "Renderer versions"): major for contract changes (data.json, page.oui), minor for new output,
 * patch for fixes that change markup.
 *
 * It is also the islands' compatibility stamp: the client hydrates an island only inside an article of this exact
 * version (islands/hydrate.ts). So any change to an island's props or markup must bump it, or old pages would
 * hydrate against props they were not rendered with (FP-5).
 */
export const RENDERER_VERSION = "1.3.3";
export const RENDERER_NAME = "news-renderer";
export const rendererTag = () => `${RENDERER_NAME} ${RENDERER_VERSION}`;
