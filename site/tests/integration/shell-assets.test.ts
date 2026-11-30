import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SHELL_ASSETS } from "../../src/renderer/assets";
import { distFiles, distRoot } from "../support/dist";

// Articles in R2 link these two files by name (renderer/assets.ts); the build must write them under those names.
describe("shell assets (the files Plate's articles link)", () => {
  distFiles(); // fails with the "run the build" message when dist/ is missing
  const file = (url: string) => join(distRoot, url);
  const all = [...SHELL_ASSETS.stylesheets, SHELL_ASSETS.script];

  it("writes the stylesheet and the island script under their fixed names", () => {
    for (const url of all) expect(existsSync(file(url)), url).toBe(true);
    expect(readFileSync(file(SHELL_ASSETS.stylesheets[0] as string), "utf8")).toContain(".article");
  });

  it("ships every chunk the island script loads", () => {
    const code = readFileSync(file(SHELL_ASSETS.script), "utf8");
    const chunks = [...code.matchAll(/_astro\/[\w.-]+\.js/g)].map((m) => `/${m[0]}`);
    expect(chunks.length).toBeGreaterThan(0);
    for (const url of chunks) expect(existsSync(file(url)), url).toBe(true);
  });

  /** Cloudflare's _headers: a path pattern line, then indented `Name: value` lines. `*` is a splat. */
  const rules = readFileSync(join(distRoot, "_headers"), "utf8")
    .split(/\r?\n(?=\S)/)
    .map((block) => {
      const [pattern, ...lines] = block.split(/\r?\n/);
      const cache = lines.map((l) => /^\s*cache-control:\s*(.*)$/i.exec(l)?.[1]).find(Boolean) ?? "";
      return { pattern: (pattern as string).trim(), cache };
    });
  const cacheOf = (url: string) =>
    rules
      .filter(({ pattern }) => (pattern.endsWith("*") ? url.startsWith(pattern.slice(0, -1)) : url === pattern))
      .map((r) => r.cache);

  it("serves the fixed names with a revalidating Cache-Control, never immutable", () => {
    for (const url of all) {
      const values = cacheOf(url);
      expect(values.length, `${url} has a rule`).toBeGreaterThan(0);
      for (const v of values) {
        expect(v, url).not.toMatch(/immutable/i);
        expect(v, url).toMatch(/must-revalidate|no-cache/);
        expect(Number(/max-age=(\d+)/.exec(v)?.[1] ?? 0), url).toBeLessThanOrEqual(3600);
      }
    }
  });

  it("keeps the hashed chunks under /_astro/ immutable", () => {
    expect(cacheOf("/_astro/shell-BarChartPlot.client.abc123.js").join(" ")).toMatch(/immutable/);
  });
});
