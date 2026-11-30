// @ts-check

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import cloudflare from "@astrojs/cloudflare";
import react from "@astrojs/react";
import { defineConfig } from "astro/config";
import { build } from "vite";
import { SHELL_CACHE_CONTROL } from "./src/renderer/assets.ts";

/**
 * Fixture pages live in src/pages/_fixtures/. Astro never routes an underscore folder on its own, so this
 * integration adds them, at /fixtures/…, only for test and CI builds (NEWS_FIXTURES=1). A production build never
 * sees them, so none of their code or styles reaches dist/. The OpenUI spike's routes (ADR 0001) need OPENUI_SPIKE=1.
 * @returns {import("astro").AstroIntegration}
 */
function fixturePages() {
  return {
    name: "news-fixture-pages",
    hooks: {
      "astro:config:setup": ({ injectRoute }) => {
        if (process.env.NEWS_FIXTURES === "1") {
          const dir = "./src/pages/_fixtures";
          injectRoute({ pattern: "/fixtures/renderer/[bundle]", entrypoint: `${dir}/renderer/[bundle]/index.astro` });
          injectRoute({
            pattern: "/fixtures/renderer/[bundle]/[...file]",
            entrypoint: `${dir}/renderer/[bundle]/[...file].ts`,
          });
          injectRoute({ pattern: "/fixtures/primitives/[name]", entrypoint: `${dir}/primitives/[name].astro` });
          injectRoute({
            pattern: "/fixtures/components/[name]/[fixture]",
            entrypoint: `${dir}/components/[name]/[fixture]/index.astro`,
          });
          injectRoute({
            pattern: "/fixtures/components/[name]/[fixture]/[...file]",
            entrypoint: `${dir}/components/[name]/[fixture]/[...file].ts`,
          });
          injectRoute({ pattern: "/fixtures/images/[file]", entrypoint: `${dir}/images/[file].ts` });
          injectRoute({ pattern: "/fixtures/pages/[page]", entrypoint: `${dir}/pages/[page]/index.astro` });
          injectRoute({ pattern: "/fixtures/pages/[page]/[...file]", entrypoint: `${dir}/pages/[page]/[...file].ts` });
        }
        if (process.env.OPENUI_SPIKE === "1") {
          injectRoute({
            pattern: "/fixtures/openui-ssr/[approach]",
            entrypoint: "./src/pages/_fixtures/openui-ssr/[approach].astro",
          });
        }
      },
    },
  };
}

/**
 * The local preview of a draft curation (ADR 0010, section 6): PUT and DELETE /__preview/curation, added only for
 * builds made with NEWS_PREVIEW=1. A production build has no such route and none of src/preview.ts.
 * @returns {import("astro").AstroIntegration}
 */
function previewRoutes() {
  return {
    name: "news-preview",
    hooks: {
      "astro:config:setup": ({ injectRoute }) => {
        if (process.env.NEWS_PREVIEW === "1")
          injectRoute({ pattern: "/__preview/curation", entrypoint: "./src/pages/_preview/curation.ts" });
      },
    },
  };
}

/**
 * Articles in R2 link the shell's stylesheet and island script by fixed name (src/renderer/assets.ts), but Astro
 * hashes everything it bundles. After the build, bundle the same two entries again into the client directory under
 * those names, in /shell/, not /_astro/: the adapter marks /_astro/* immutable for a year, which a name that keeps its
 * meaning across deploys must not be, so /shell/* gets its own revalidating rule in _headers. The island script's
 * chunks are hashed, get a shell- prefix so they never shadow the pages' own, and stay in /_astro/ (immutable).
 * @returns {import("astro").AstroIntegration}
 */
function shellAssets() {
  return {
    name: "news-shell-assets",
    hooks: {
      "astro:build:done": async ({ dir }) => {
        const out = fileURLToPath(dir);
        await build({
          root: fileURLToPath(new URL(".", import.meta.url)),
          configFile: false,
          logLevel: "error",
          publicDir: false,
          oxc: { jsx: { runtime: "automatic" } },
          build: {
            outDir: out,
            emptyOutDir: false,
            rollupOptions: {
              input: { islands: "./src/renderer/islands/entry.client.ts", site: "./src/styles/site.css" },
              output: {
                entryFileNames: "shell/[name].js",
                chunkFileNames: "_astro/shell-[name].[hash].js",
                assetFileNames: (info) =>
                  info.names?.includes("site.css") ? "shell/site.css" : "_astro/shell-[name].[hash][extname]",
              },
            },
          },
        });
        // The adapter writes /_astro/* to _headers; add ours after it, whichever hook ran first.
        const headers = join(out, "_headers");
        const have = existsSync(headers) ? readFileSync(headers, "utf8") : "";
        if (!have.includes("/shell/*")) {
          const sep = have && !have.endsWith("\n") ? "\n" : "";
          writeFileSync(headers, `${have}${sep}/shell/*\n  Cache-Control: ${SHELL_CACHE_CONTROL}\n`);
        }
      },
    },
  };
}

// Static article pages are rendered on the laptop and served from R2. This is the `site` Worker (ADR 0010): pages
// that list pages declare `prerender = false` and render on request; everything else is prerendered at build, in
// Node (the renderer and the fixtures read files). No sessions: the adapter would add a KV binding for them.
export default defineConfig({
  site: "https://news.karthik.nz",
  output: "static",
  // Only tests/integration/ssr-build.test.ts sets this, to build a production Worker beside the one under test.
  outDir: process.env.NEWS_OUT_DIR ?? "./dist",
  // Vitest compiles .astro and .tsx through this config; the adapter's workerd plugin has no place there.
  adapter: process.env.VITEST ? undefined : cloudflare({ prerenderEnvironment: "node", imageService: "passthrough" }),
  session: false,
  integrations: [react(), fixturePages(), previewRoutes(), shellAssets()],
  vite: { define: { __NEWS_PREVIEW__: JSON.stringify(process.env.NEWS_PREVIEW === "1") } },
  server: { host: "127.0.0.1", port: 4321 },
});
