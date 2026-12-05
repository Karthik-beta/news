// Sixth tester round on the fixture pages of #17 (pipeline/fixtures/SIGNOFF.md, "Sixth round"), after 6edd5bf. The
// shared preload list (SHELL_ASSETS.preloadFonts, now read by the renderer, Shell.astro, StaticPage.astro and the
// fixture layout) touches every server-rendered page, so these tests check it on the stored articles and on the SSR
// and static pages alike: each preloaded face is the one the page then uses (one download, used by a loaded face), and nothing moves while the fonts load, at every screen size. FP-16 on the SSR masthead and on
// Search, which the fifth round's test left out.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { SHELL_ASSETS } from "../../src/renderer/assets";
import { cumulativeLayoutShift, expect, gotoPage, setTextSize, test } from "./fixtures";

const BUNDLES = join(process.cwd(), "..", "pipeline", "fixtures", "pages");
const STAND_IN = join(process.cwd(), "src", "renderer", "fixtures", "images", "orbit-1600x900.svg");
const STORED = ["earnings", "explainer", "macro-release", "major-report", "news-story", "policy-decision", "science"];
/** One page per SSR view and the static layout: home, a category hub, latest, search, two static pages. */
const SSR = ["/", "/economy", "/latest", "/search", "/about/", "/methodology/"];
const articlePath = (name: string) => `/2026/12/fixture-${name}/`;
const TYPES: Record<string, string> = {
  html: "text/html; charset=utf-8",
  md: "text/markdown; charset=utf-8",
  csv: "text/csv; charset=utf-8",
  json: "application/json; charset=utf-8",
};

/** The committed bundle at its article URL, as R2 serves it (the same stand-in as the reader spec). */
async function serveBundle(page: Page, name: string): Promise<void> {
  await page.route(`**${articlePath(name)}**`, async (route) => {
    const rel = decodeURIComponent(new URL(route.request().url()).pathname.slice(articlePath(name).length));
    const file = rel === "" ? "index.html" : rel;
    try {
      const body = readFileSync(join(BUNDLES, name, file));
      await route.fulfill({ status: 200, contentType: TYPES[file.split(".").pop() ?? ""] ?? "text/plain", body });
    } catch {
      await route.fulfill({ status: 404, body: "not in the bundle" });
    }
  });
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)[^/]+\/.*\.(jpe?g|png|webp|gif|svg)(\?.*)?$/i, (route) =>
    route.fulfill({ status: 200, contentType: "image/svg+xml", body: readFileSync(STAND_IN) }),
  );
}

/** For each preloaded file: how often it was fetched, and whether a loaded @font-face of the page uses it. */
const preloadUse = (page: Page) =>
  page.evaluate((hrefs) => {
    const fetched = performance
      .getEntriesByType("resource")
      .map((e) => new URL(e.name).pathname)
      .filter((p) => hrefs.includes(p));
    const sheets = [...document.styleSheets].flatMap((s) => {
      try {
        return [...s.cssRules];
      } catch {
        return [];
      }
    });
    const faces = sheets.filter((r): r is CSSFontFaceRule => r instanceof CSSFontFaceRule);
    const loaded = [...document.fonts].filter((f) => f.status === "loaded");
    return hrefs.map((href) => {
      const rule = faces.find((r) => r.style.getPropertyValue("src").includes(href));
      const family = rule?.style.getPropertyValue("font-family").replace(/["']/g, "").trim();
      const weight = rule?.style.getPropertyValue("font-weight").trim();
      return {
        href,
        fetches: fetched.filter((p) => p === href).length,
        used: loaded.some((f) => f.family.replace(/["']/g, "") === family && f.weight === weight),
      };
    });
  }, SHELL_ASSETS.preloadFonts);

/**
 * `unusedAllowed`: the static pages (StaticPage.astro) set no text in Fira Sans 600, so its preload is a download they
 * never use (O-14, a pre-existing observation: StaticPage preloaded it before 6edd5bf too); recorded, not failed.
 */
async function expectPreloadsUsed(page: Page, unusedAllowed: string[] = []): Promise<void> {
  const heads = await page
    .locator('head link[rel="preload"][as="font"]')
    .evaluateAll((ls) => ls.map((l) => l.getAttribute("href")));
  expect(heads, "the head preloads the shared list").toEqual(SHELL_ASSETS.preloadFonts);
  for (const u of await preloadUse(page)) {
    if (unusedAllowed.includes(u.href) && !u.used) {
      test.info().annotations.push({ type: "O-14 preloaded, not used", description: u.href });
      expect(u.fetches, `${u.href}: fetched once`).toBe(1);
      continue;
    }
    expect(u, `${u.href}: fetched once and used by a loaded face`).toEqual({ href: u.href, fetches: 1, used: true });
  }
}

/** Pairs of visible x-axis labels (HTML spans, ChartFigure/plot.tsx) whose boxes overlap, per chart. */
const axisLabelOverlaps = (page: Page) =>
  page.locator(".chart-plot__x").evaluateAll((axes) =>
    axes.flatMap((axis, n) => {
      const ls = [...axis.querySelectorAll(".chart-plot__x-label")]
        .map((l) => ({ text: l.textContent?.trim() ?? "", r: l.getBoundingClientRect() }))
        .filter((l) => l.r.width > 0 && l.r.height > 0);
      const out: string[] = [];
      for (let i = 0; i < ls.length; i++)
        for (let j = i + 1; j < ls.length; j++) {
          const a = ls[i].r;
          const b = ls[j].r;
          const x = Math.min(a.right, b.right) - Math.max(a.left, b.left);
          const y = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
          if (x > 0.5 && y > 0.5) out.push(`axis ${n}: "${ls[i].text}" and "${ls[j].text}" overlap ${x.toFixed(1)}px`);
        }
      return out;
    }),
  );

for (const name of STORED) {
  test.describe(`sixth round: stored ${name}`, () => {
    test.beforeEach(async ({ page }) => serveBundle(page, name));

    test("each preloaded face is fetched once and used, and the page shifts less than 0.1 (Chromium CLS)", async ({
      page,
      browserName,
    }) => {
      await gotoPage(page, articlePath(name));
      await expectPreloadsUsed(page);
      if (browserName === "chromium") {
        const cls = await cumulativeLayoutShift(page);
        test.info().annotations.push({ type: "CLS", description: String(cls) });
        expect(cls ?? 0).toBeLessThan(0.1);
      }
    });

    // Skill, "Different screens": no label collisions at any size. The x-axis labels are HTML spans over the plot
    // (ChartFigure/plot.tsx), which the earlier rounds' SVG and viewport checks never compared with each other.
    test("FP-18 no two x-axis labels of a chart overlap", async ({ page }, info) => {
      const width = info.project.use.viewport?.width;
      test.fail(
        name === "policy-decision" && (width === 320 || width === 360),
        "FP-18: the step chart's 2023 (pinned to the plot's start) runs into 2024 at 320 and 360 (open)",
      );
      await gotoPage(page, articlePath(name));
      expect(await axisLabelOverlaps(page)).toEqual([]);
    });

    test("FP-18 at 200% text no two x-axis labels of a chart overlap", async ({ page }, info) => {
      const width = info.project.use.viewport?.width;
      test.fail(
        name === "policy-decision" && width === 600,
        "FP-18: at 200% text the step chart's 2023 runs into 2024 at 600 (open)",
      );
      await gotoPage(page, articlePath(name));
      await setTextSize(page, 200);
      await page.waitForTimeout(200);
      expect(await axisLabelOverlaps(page)).toEqual([]);
    });

    test("FP-16 forced colours: Search draws no underline either", { tag: "@forced-colors" }, async ({ page }) => {
      await gotoPage(page, articlePath(name));
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      const search = await page.locator(".masthead__search").evaluate((e) => getComputedStyle(e).borderBottomColor);
      expect([bg, "rgba(0, 0, 0, 0)"]).toContain(search);
    });
  });
}

for (const path of SSR) {
  test.describe(`sixth round: SSR ${path}`, () => {
    test("each preloaded face is fetched once and used, and the page shifts less than 0.1 (Chromium CLS)", async ({
      page,
      browserName,
    }) => {
      await gotoPage(page, path);
      await expectPreloadsUsed(
        page,
        path.endsWith("/") && path !== "/" ? ["/fonts/fira-sans-latin-600-normal.woff2"] : [],
      );
      if (browserName === "chromium") {
        const cls = await cumulativeLayoutShift(page);
        test.info().annotations.push({ type: "CLS", description: String(cls) });
        expect(cls ?? 0).toBeLessThan(0.1);
      }
    });

    // components.md "Masthead": the current section is the underlined one; under forced colours too (FP-16).
    test("FP-16 forced colours: at most the current section is underlined, Search never", {
      tag: "@forced-colors",
    }, async ({ page }) => {
      await gotoPage(page, path);
      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      const links = await page.locator(".masthead__link, .masthead__search").evaluateAll((ls) =>
        ls.map((l) => ({
          text: l.textContent?.trim(),
          current: l.getAttribute("aria-current") === "page",
          colour: getComputedStyle(l).borderBottomColor,
          width: getComputedStyle(l).borderBottomWidth,
        })),
      );
      expect(links.length).toBeGreaterThanOrEqual(6);
      const underlined = links.filter((l) => l.width !== "0px" && ![bg, "rgba(0, 0, 0, 0)"].includes(l.colour));
      expect(underlined.map((l) => l.text)).toEqual(links.filter((l) => l.current).map((l) => l.text));
      if (path === "/economy") expect(underlined.map((l) => l.text)).toEqual(["Economy"]);
    });
  });
}

// The fixture layout (the earlier rounds' route, /fixtures/pages/<page>/) reads the same list.
for (const name of STORED) {
  test(`sixth round: fixture route ${name} preloads the shared list, each face used, shifts less than 0.1`, async ({
    page,
    browserName,
  }) => {
    await gotoPage(page, `/fixtures/pages/${name}/`);
    await expectPreloadsUsed(page);
    if (browserName === "chromium") {
      const cls = await cumulativeLayoutShift(page);
      test.info().annotations.push({ type: "CLS", description: String(cls) });
      expect(cls ?? 0).toBeLessThan(0.1);
    }
  });
}
