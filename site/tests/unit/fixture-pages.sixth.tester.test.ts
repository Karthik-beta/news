// Sixth tester round on the fixture pages of #17 (pipeline/fixtures/SIGNOFF.md, "Sixth round"): the fixes of 6edd5bf
// as the bundles store them and as the shared sources hold them. FP-17 (the third font preload, one list for every
// SSR page and every stored page), FP-15 (the five sections in the Clerk seed, names and order too), and the decision
// block's change reference written once.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { JSDOM } from "jsdom";
import { describe, expect, it } from "vitest";
import { SECTIONS } from "../../src/components/Masthead/Masthead";
import { SHELL_ASSETS } from "../../src/renderer/assets";
import { renderComponentFixture } from "../../src/renderer/fixtures/component-pages";
import { ARTICLE_SECTIONS } from "../../src/renderer/render";
import { repoRoot } from "../support/tokens";

const BUNDLES = join(repoRoot, "pipeline/fixtures/pages");
const PAGES = readdirSync(BUNDLES, { withFileTypes: true })
  .filter((d) => d.isDirectory() && existsSync(join(BUNDLES, d.name, "index.html")))
  .map((d) => d.name)
  .sort();

const doc = (html: string) => new JSDOM(html).window.document;
const stored = (page: string) => doc(readFileSync(join(BUNDLES, page, "index.html"), "utf8"));

describe("sixth round: FP-17, one preload list for every page", () => {
  it("finds the seven stored pages", () => {
    expect(PAGES).toEqual([
      "earnings",
      "explainer",
      "macro-release",
      "major-report",
      "news-story",
      "policy-decision",
      "science",
    ]);
  });

  it("the list holds the masthead's Fira Sans 500 beside Literata and Fira Sans 600, each a self-hosted file", () => {
    expect(SHELL_ASSETS.preloadFonts).toEqual([
      "/fonts/literata-latin-opsz-normal.woff2",
      "/fonts/fira-sans-latin-600-normal.woff2",
      "/fonts/fira-sans-latin-500-normal.woff2",
    ]);
    const fontsCss = readFileSync(join(repoRoot, "site/src/styles/fonts.css"), "utf8");
    for (const href of SHELL_ASSETS.preloadFonts) {
      // The @font-face rule must name the same URL, or the preload is a second download the page never uses.
      expect(fontsCss, href).toContain(`url("${href}")`);
    }
  });

  for (const page of PAGES) {
    it(`${page}: the stored head preloads exactly the shared list, crossorigin, before the stylesheet`, () => {
      const d = stored(page);
      const links = [...d.head.querySelectorAll("link")];
      const preloads = links.filter((l) => l.rel === "preload");
      expect(preloads.map((l) => l.getAttribute("href"))).toEqual(SHELL_ASSETS.preloadFonts);
      for (const l of preloads) {
        expect(l.getAttribute("as")).toBe("font");
        expect(l.getAttribute("type")).toBe("font/woff2");
        expect(l.hasAttribute("crossorigin")).toBe(true);
      }
      const sheet = links.findIndex((l) => l.rel === "stylesheet");
      expect(sheet).toBeGreaterThan(-1);
      for (const l of preloads) expect(links.indexOf(l)).toBeLessThan(sheet);
    });

    // 1.3.1 at this round; 1.3.2 since the FP-18 fix, 1.3.3 since FP-19/FP-20 re-rendered the bundles.
    it(`${page}: stamped with renderer 1.3.3`, () => {
      const meta = JSON.parse(readFileSync(join(BUNDLES, page, "meta.json"), "utf8"));
      expect(JSON.stringify(meta)).toContain("1.3.3");
    });
  }

  // Shell.astro, StaticPage.astro and the fixture layout must read the list, not repeat it: a fourth face added later
  // reaches every page or none.
  for (const file of [
    "site/src/views/Shell.astro",
    "site/src/layouts/StaticPage.astro",
    "site/src/renderer/fixtures/FixtureLayout.astro",
  ]) {
    it(`${file} preloads from SHELL_ASSETS.preloadFonts and names no font file of its own`, () => {
      const src = readFileSync(join(repoRoot, file), "utf8");
      expect(src).toContain("SHELL_ASSETS.preloadFonts.map(");
      expect(src).not.toMatch(/\/fonts\/[a-z0-9-]+\.woff2/);
    });
  }
});

describe("sixth round: FP-15, the seed's top level is the masthead, name for name", () => {
  it("slugs, names and order match the stored masthead and Masthead's SECTIONS", () => {
    const src = readFileSync(join(repoRoot, "cli/crates/news-clerk/src/rules.rs"), "utf8");
    const start = src.indexOf("pub const TAXONOMY");
    const block = src.slice(start, src.indexOf("];", start));
    const top = [...block.matchAll(/\(None,\s*"([^"]+)",\s*"([^"]+)"\)/g)].map((m) => ({ slug: m[1], name: m[2] }));
    expect(top.map((t) => t.slug)).toEqual(ARTICLE_SECTIONS.map((s) => s.href.replace(/^\/|\/$/g, "")));
    expect(top.map((t) => t.name)).toEqual(SECTIONS.map((s) => s.label));
  });

  for (const page of PAGES) {
    it(`${page}: the stored masthead links the five sections in order, one marked current`, () => {
      const nav = stored(page).querySelector("header.masthead nav");
      const links = [...(nav?.querySelectorAll("a") ?? [])];
      expect(links.map((a) => a.textContent?.trim())).toEqual(["Tech", "Business", "Finance", "Economy", "Science"]);
      expect(links.filter((a) => a.getAttribute("aria-current") === "page")).toHaveLength(1);
    });
  }
});

describe("sixth round: the decision's change reference sits once", () => {
  const changeRef = (d: Document) =>
    [...d.querySelectorAll(".policy-decision__change, .policy-decision__change [data-ref]")]
      .map((e) => e.getAttribute("data-ref"))
      .filter(Boolean);

  it("stored policy-decision: once, on the cited size, and the dd itself carries none", () => {
    const d = stored("policy-decision");
    const dd = d.querySelector(".policy-decision__change");
    expect(dd?.textContent).toBe("Raised by 0.25 points");
    expect(dd?.hasAttribute("data-ref")).toBe(false);
    const refs = changeRef(d);
    expect(refs).toHaveLength(1);
    expect(dd?.querySelector(".cited")?.getAttribute("data-ref")).toBe(refs[0]);
    // And nowhere else in the article is it repeated as a second element of the decision block.
    expect(d.querySelectorAll(`.policy-decision [data-ref="${refs[0]}"]`)).toHaveLength(1);
  });

  it("component fixtures: a rise cites its size once; 'Unchanged' carries the reference on the line; none, no line", () => {
    const d = doc(renderComponentFixture("PolicyDecision", "edge-cases").html);
    const blocks = [...d.querySelectorAll(".policy-decision")];
    const [raised, held, bare] = blocks;
    const one = (b: Element | undefined) =>
      [...(b?.querySelectorAll(".policy-decision__change, .policy-decision__change [data-ref]") ?? [])]
        .map((e) => e.getAttribute("data-ref"))
        .filter(Boolean);
    expect(raised?.querySelector(".policy-decision__change")?.hasAttribute("data-ref")).toBe(false);
    expect(one(raised)).toEqual(["dp_test_policy_change_bp"]);
    expect(held?.querySelector(".policy-decision__change")?.textContent).toBe("Unchanged");
    expect(held?.querySelector(".policy-decision__change")?.getAttribute("data-ref")).toBe(
      "dp_test_policy_change_zero",
    );
    expect(one(held)).toEqual(["dp_test_policy_change_zero"]);
    expect(bare?.querySelector(".policy-decision__change")).toBeNull();
  });
});
