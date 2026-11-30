import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SHELL_ASSETS } from "../../src/renderer/assets";
import { distFiles, distRoot } from "../support/dist";

// Articles in R2 link these two files by name (renderer/assets.ts); the build must write them under those names.
describe("shell assets (the files Plate's articles link)", () => {
  distFiles(); // fails with the "run the build" message when dist/ is missing
  const file = (url: string) => join(distRoot, url);

  it("writes the stylesheet and the island script under their fixed names", () => {
    for (const url of [...SHELL_ASSETS.stylesheets, SHELL_ASSETS.script]) expect(existsSync(file(url)), url).toBe(true);
    expect(readFileSync(file(SHELL_ASSETS.stylesheets[0] as string), "utf8")).toContain(".article");
  });

  it("ships every chunk the island script loads", () => {
    const code = readFileSync(file(SHELL_ASSETS.script), "utf8");
    const chunks = [...code.matchAll(/_astro\/[\w.-]+\.js/g)].map((m) => `/${m[0]}`);
    expect(chunks.length).toBeGreaterThan(0);
    for (const url of chunks) expect(existsSync(file(url)), url).toBe(true);
  });
});
