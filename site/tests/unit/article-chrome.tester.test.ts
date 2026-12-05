// Fifth tester round on the fixture pages of #17 (pipeline/fixtures/SIGNOFF.md, "Fifth round"): the masthead the
// renderer writes into every stored article (ADR 0010, "Article chrome") against the taxonomy production serves.
// Production's taxonomy is the Clerk seed (cli/crates/news-clerk/src/rules.rs, `TAXONOMY`), synced to the api by
// Press (`PUT /v1/taxonomy`); a category hub answers only for a node it holds, and the SSR masthead lists exactly its
// top-level nodes (src/server/views.ts). The stored masthead lists ARTICLE_SECTIONS, fixed in the renderer.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ARTICLE_SECTIONS } from "../../src/renderer/render";
import { repoRoot } from "../support/tokens";

/** Top-level slugs of the Clerk taxonomy seed: `(None, "<slug>", "<name>")` rows. */
function seedTopLevel(): string[] {
  const src = readFileSync(join(repoRoot, "cli/crates/news-clerk/src/rules.rs"), "utf8");
  const block = src.slice(src.indexOf("pub const TAXONOMY"), src.indexOf("];", src.indexOf("pub const TAXONOMY")));
  return [...block.matchAll(/\(None,\s*"([^"]+)"/g)].map((m) => m[1] as string);
}

describe("stored masthead against the production taxonomy", () => {
  it("reads the seed (guards the parser above)", () => {
    expect(seedTopLevel()).toEqual(expect.arrayContaining(["economy", "finance", "science"]));
  });

  // FP-15 (minor, open): the seed holds economy, finance and science only, so on the live site /tech and /business
  // answer 404 from every stored article's masthead, and the stored masthead (five sections) differs from the SSR
  // pages' (three). Fix: seed the PRD's five launch categories (tech, business), or build the sections from the same
  // list the seed uses; then this becomes a plain `it`.
  it.fails("FP-15 every section the stored masthead links is a top-level node of the taxonomy seed", () => {
    const seeded = new Set(seedTopLevel());
    const missing = ARTICLE_SECTIONS.map((s) => s.href.replace(/^\//, "")).filter((slug) => !seeded.has(slug));
    expect(missing).toEqual([]);
  });
});
