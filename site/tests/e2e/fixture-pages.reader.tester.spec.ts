// Fourth tester round on the seven fixture pages of #17 (news-component-testing): the page as readers get it, and the
// pointer paths the earlier rounds left to the keyboard. fixture-pages.tester.spec.ts tests each article inside the
// fixture layout (/fixtures/pages/<page>/). Readers get something else: the bundle's own index.html, stored in R2 and
// served at /<yyyy>/<mm>/<slug>/ with nothing added (ADR 0010), linking /shell/site.css and /shell/islands.js by fixed
// name. These tests serve each committed index.html byte for byte at an article URL of the local site, with its bundle
// files beside it, so the shell assets, the island script, the head and the relative links are the production ones.
// Then: chart tooltips on hover (mouse) and tap (touch), a tap outside closing them, and the data table opened by
// pointer. Sign-off: pipeline/fixtures/SIGNOFF.md, "Fourth round".
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import type { Locator, Page } from "@playwright/test";
import { RENDERER_VERSION } from "../../src/renderer/version";
import { expectInsideViewport, expectNoClippedText } from "./components/primitives";
import {
  cumulativeLayoutShift,
  expect,
  expectAccessible,
  expectDesignFonts,
  expectNoSidewaysScroll,
  expectNoSmallText,
  expectTargetSize,
  expectTheme,
  gotoPage,
  setTheme,
  test,
  watchLayoutShift,
} from "./fixtures";

const BUNDLES = join(process.cwd(), "..", "pipeline", "fixtures", "pages");
const STAND_IN = join(process.cwd(), "src", "renderer", "fixtures", "images", "orbit-1600x900.svg");
const PAGES: Record<string, string[]> = {
  earnings: ["profit", "costs"],
  explainer: ["chart"],
  "macro-release": ["rate"],
  "major-report": ["years"],
  "news-story": [],
  "policy-decision": ["path"],
  science: [],
};
/** The island-page budget (site/TESTING.md, "Lints and budgets"). */
const ISLAND_PAGE_JS_GZIP = 80 * 1024;

const articlePath = (name: string) => `/2026/12/fixture-${name}/`;
const fixturePath = (name: string) => `/fixtures/pages/${name}/`;
const TYPES: Record<string, string> = {
  html: "text/html; charset=utf-8",
  md: "text/markdown; charset=utf-8",
  csv: "text/csv; charset=utf-8",
  json: "application/json; charset=utf-8",
};

/** Serves the committed bundle of `name` at its article URL, as R2 would: index.html and the files beside it. */
async function serveBundle(page: Page, name: string): Promise<void> {
  await page.route(`**${articlePath(name)}**`, async (route) => {
    const rel = decodeURIComponent(new URL(route.request().url()).pathname.slice(articlePath(name).length));
    const file = rel === "" ? "index.html" : rel;
    let body: Buffer;
    try {
      body = readFileSync(join(BUNDLES, name, file));
    } catch {
      return route.fulfill({ status: 404, body: "not in the bundle" });
    }
    await route.fulfill({ status: 200, contentType: TYPES[file.split(".").pop() ?? ""] ?? "text/plain", body });
  });
  // Press rehosts a page's images on publish (the brief's `rehost`); until then the bundle points at the source, as
  // the fixture route notes. The stand-in plays the rehosted copy so no test reaches a third party; the head test
  // records the off-site addresses the stored page names.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)[^/]+\/.*\.(jpe?g|png|webp|gif|svg)(\?.*)?$/i, (route) =>
    route.fulfill({ status: 200, contentType: "image/svg+xml", body: readFileSync(STAND_IN) }),
  );
}

/** Waits until every chart island on the page has hydrated. */
async function hydrateAll(page: Page): Promise<void> {
  const islands = page.locator("[data-island]");
  for (let i = 0; i < (await islands.count()); i++) {
    await islands.nth(i).scrollIntoViewIfNeeded();
    await expect(islands.nth(i).locator("[data-hydrated='true']")).toHaveCount(1);
  }
}

/** Visible text of an element without its closed popovers, whitespace collapsed. */
const readText = (loc: Locator) =>
  loc.evaluate((el) => {
    const clone = el.cloneNode(true) as HTMLElement;
    for (const p of clone.querySelectorAll("[popover]")) p.remove();
    return (clone.textContent ?? "").replace(/\s+/g, " ").trim();
  });

/** Pages whose data tables are wider than the column because their figure column heads never wrap (FP-13). */
const FP13 = new Set(["explainer", "macro-release"]);

for (const [name, charts] of Object.entries(PAGES)) {
  // charts.md "Tables as charts": numbers right-aligned in tabular figures; wide tables scroll sideways with the first
  // column fixed. A table of two or three columns is not wide: the earlier rounds' checks skip anything inside a
  // scrolling box, so a column head set on one line (DataTable.css: `.is-number { white-space: nowrap }`, which the
  // head cells carry too) pushed the figures out of view unseen. At 1440 the explainer's table shows "337.5" for
  // 337.511, its last digits under the scroller's edge; on phones no figure of either page's tables is in view.
  test(`${name}: every figure of a data table of up to three columns is in view without scrolling the table`, async ({
    page,
  }) => {
    test.fail(FP13.has(name), "FP-13: a figure column head on one line widens the table past its column (open)");
    await gotoPage(page, fixturePath(name));
    for (const d of await page.locator("figure details").all()) await d.evaluate((el) => el.setAttribute("open", ""));
    const tables = await page.locator(".data-table__scroll").evaluateAll((ss) =>
      ss.map((s) => {
        const table = s.querySelector("table") as HTMLTableElement;
        const box = s.getBoundingClientRect();
        const figures = [...table.querySelectorAll<HTMLElement>("tbody td.is-number")];
        const hidden = figures.filter((f) => {
          const r = f.getBoundingClientRect();
          return r.left < box.left - 0.5 || r.right > box.right + 0.5;
        });
        return {
          table: (s.closest("figure")?.querySelector("[id$='-title']")?.textContent ?? "").slice(0, 50),
          columns: table.querySelectorAll("thead tr:last-child th").length,
          figures: figures.length,
          hidden: hidden.map((f) => f.textContent?.trim()).slice(0, 3),
          overflow: Math.round(s.scrollWidth - s.clientWidth),
        };
      }),
    );
    for (const t of tables.filter((t) => t.columns <= 3)) {
      expect({ table: t.table, hidden: t.hidden, overflow: t.overflow }, "figures in view, nothing to scroll").toEqual({
        table: t.table,
        hidden: [],
        overflow: 0,
      });
    }
  });

  test.describe(`reader document ${name}`, () => {
    test.beforeEach(async ({ page }) => serveBundle(page, name));

    test("the head readers get: language, title, description, renderer stamp, shell assets only", async ({ page }) => {
      const requests: string[] = [];
      page.on("request", (r) => requests.push(r.url()));
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      expect(await page.locator("html").getAttribute("lang")).toBe("en-GB");
      expect(await page.title()).toBe(await readText(page.locator("article h1")));
      expect(await page.locator('meta[name="description"]').getAttribute("content")).toBe(
        await readText(page.locator("article .text-standfirst")),
      );
      expect(await page.locator('meta[name="generator"]').getAttribute("content")).toBe(
        `news-renderer ${RENDERER_VERSION}`,
      );
      expect(await page.locator("article").getAttribute("data-renderer")).toBe(`news-renderer ${RENDERER_VERSION}`);
      expect(await page.locator('meta[name="viewport"]').getAttribute("content")).toBe(
        "width=device-width, initial-scale=1",
      );
      const sheets = await page
        .locator('link[rel="stylesheet"]')
        .evaluateAll((ls) => ls.map((l) => l.getAttribute("href")));
      expect(sheets).toEqual(["/shell/site.css"]);
      const scripts = await page.locator("script[src]").evaluateAll((ss) => ss.map((s) => s.getAttribute("src")));
      expect(scripts).toEqual(charts.length > 0 ? ["/shell/islands.js"] : []);
      const origin = new URL(page.url()).origin;
      const offSite = requests.filter((u) => !u.startsWith(origin) && !u.startsWith("data:"));
      const images = await page.locator("article img").evaluateAll((is) => is.map((i) => i.getAttribute("src") ?? ""));
      // The only off-site requests are the photographs Press will rehost; nothing else (fonts, scripts, styles).
      expect(
        offSite.filter((u) => !images.includes(u)),
        "no third-party request but images awaiting rehost",
      ).toEqual([]);
      if (offSite.length > 0)
        test.info().annotations.push({ type: "images awaiting rehost", description: offSite.join(" ") });
    });

    test("reads at this screen size, as stored", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await expect(page.locator("article h1")).toHaveCount(1);
      await expectNoSidewaysScroll(page);
      await expectInsideViewport(page);
      await expectNoClippedText(page);
      await expectNoSmallText(page);
      await expectTargetSize(page);
      await expectDesignFonts(page);
    });

    test("no WCAG 2.2 AA violations in either theme, as stored", { tag: "@a11y" }, async ({ page, theme }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await expectTheme(page, theme);
      await expectAccessible(page);
      const other = theme === "light" ? "dark" : "light";
      await setTheme(page, other);
      await expectTheme(page, other);
      await expectAccessible(page);
    });

    test("the fixture route shows the stored article unchanged", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      const stored = await readText(page.locator("article"));
      const storedBox = await page.locator("article").boundingBox();
      await gotoPage(page, fixturePath(name));
      await hydrateAll(page);
      expect(await readText(page.locator("article"))).toBe(stored);
      const fixtureBox = await page.locator("article").boundingBox();
      expect(fixtureBox?.width, "same measure").toBeCloseTo(storedBox?.width ?? 0, 0);
      expect(fixtureBox?.x, "same position").toBeCloseTo(storedBox?.x ?? 0, 0);
    });

    test("JavaScript within budget only where there are charts; no layout shift after the fonts", async ({ page }) => {
      const scripts: { url: string; body: Promise<Buffer> }[] = [];
      page.on("response", (r) => {
        if (r.request().resourceType() === "script") scripts.push({ url: r.url(), body: r.body() });
      });
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      const bodies = await Promise.all(scripts.map((s) => s.body));
      const gzip = bodies.reduce((n, b) => n + gzipSync(b).length, 0);
      test
        .info()
        .annotations.push({ type: "JS gzip bytes (shell island script and chunks)", description: String(gzip) });
      if (charts.length === 0)
        expect(
          scripts.map((s) => s.url),
          "no JavaScript",
        ).toEqual([]);
      else expect(gzip).toBeLessThanOrEqual(ISLAND_PAGE_JS_GZIP);
      const shift = await watchLayoutShift(page);
      const total = await cumulativeLayoutShift(page);
      if (total !== null) {
        test.info().annotations.push({ type: "CLS since navigation, font swap included", description: String(total) });
        expect(await shift(), "layout shift after fonts loaded and islands hydrated").toBeLessThan(0.001);
      }
    });

    test("relative links resolve under the article URL: Markdown, JSON, chart downloads", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      const hrefs = await page
        .locator("article a[href]")
        .evaluateAll((as) => as.map((a) => [a.getAttribute("href") ?? "", (a as HTMLAnchorElement).href]));
      const relative = hrefs.filter(([raw]) => !/^(https?:|\/|#|mailto:)/.test(raw));
      expect(relative.map(([raw]) => raw)).toEqual(expect.arrayContaining(["index.md", "data.json"]));
      for (const [, abs] of relative) {
        expect(new URL(abs).pathname.startsWith(articlePath(name)), `${abs} stays under the article`).toBe(true);
        // Fetched from the page: page.route serves the bundle, which the test's own request context would bypass.
        const status = await page.evaluate((u) => fetch(u).then((r) => r.status), abs);
        expect(status, abs).toBe(200);
      }
      for (const chart of charts) {
        expect(
          relative.some(([raw]) => raw === `charts/${chart}.csv`),
          `CSV download for ${chart}`,
        ).toBe(true);
      }
    });

    test("prints as stored: headline, charts and sources on white, no popover open", { tag: "@print" }, async ({
      page,
    }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await page.emulateMedia({ media: "print" });
      await expect(page.locator("article h1")).toBeVisible();
      await expect(page.locator(".article__sources")).toBeVisible();
      for (const chart of charts) await expect(page.locator(`[id="${chart}-title"]`)).toBeVisible();
      expect(await page.locator("[popover]:popover-open").count()).toBe(0);
      await expectNoSidewaysScroll(page);
    });

    // design/layout.md "Article page" draws the masthead above the article and the footer below it; components.md
    // makes the skip link the first focusable element; accessibility.md lists header, nav, main and footer landmarks.
    // The stored page is the article alone. Structure, not screen size: checked once per page.
    test("FP-11 the stored article page carries the site chrome: skip link, masthead, footer", async ({
      page,
      browserName,
      theme,
    }, info) => {
      test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
      test.fail(true, "FP-11: the bundle's index.html has no skip link, masthead or footer (open)");
      await gotoPage(page, articlePath(name));
      await page.keyboard.press("Tab");
      await expect(page.locator(":focus")).toHaveText(/skip to content/i);
      await expect(page.locator("header nav, [role='banner'] nav").first()).toBeVisible();
      await expect(page.locator("footer, [role='contentinfo']").first()).toBeVisible();
    });
  });

  test.describe(`reader document ${name}: fonts`, () => {
    test.beforeEach(async ({ page }) => serveBundle(page, name));

    // The fixture layout preloads the two faces the first screen uses (FixtureLayout.astro); the stored head does not,
    // so the swap from the fallback stack moves the page once the fonts arrive. Measured over the Chromium matrix:
    // CLS since navigation up to 0.596 as stored (explainer at 768) against at most 0.022 on the fixture route, and
    // 0.001 when the same two preloads are put into the stored head. Structure: checked once per page.
    test("FP-12 the stored head preloads the web fonts the fixture layout preloads", async ({
      page,
      browserName,
      theme,
    }, info) => {
      test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
      test.fail(true, "FP-12: no font preload in the bundle's head (open)");
      await gotoPage(page, fixturePath(name));
      const wanted = await page
        .locator('link[rel="preload"][as="font"]')
        .evaluateAll((ls) => ls.map((l) => l.getAttribute("href")));
      expect(wanted.length, "the fixture layout preloads fonts").toBeGreaterThan(0);
      await gotoPage(page, articlePath(name));
      const stored = await page
        .locator('link[rel="preload"][as="font"]')
        .evaluateAll((ls) => ls.map((l) => l.getAttribute("href")));
      expect(stored).toEqual(wanted);
    });

    test("FP-12 the stored page shifts less than 0.1 while its fonts load (explainer, 768)", async ({
      page,
      browserName,
      theme,
    }, info) => {
      test.skip(
        name !== "explainer" ||
          browserName !== "chromium" ||
          theme !== "light" ||
          info.project.use.viewport?.width !== 768,
        "the worst case measured: explainer at 768, Chromium (the only engine with the layout-shift API)",
      );
      test.fail(true, "FP-12: 0.596 as stored (open)");
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await page.waitForTimeout(500);
      const total = await cumulativeLayoutShift(page);
      expect(total ?? 0).toBeLessThan(0.1);
    });
  });

  for (const chart of charts) {
    test.describe(`chart ${name}/${chart} by pointer`, () => {
      test("hover (mouse) or tap (touch) shows a tooltip of the chart's own values on screen; outside closes it", {
        tag: "@interaction",
      }, async ({ page }) => {
        await gotoPage(page, fixturePath(name));
        await hydrateAll(page);
        const figure = page.locator(`figure:has([id="${chart}-title"])`);
        const island = figure.locator("[data-island]");
        const props = (await island.getAttribute("data-props")) ?? "";
        const plot = island.getByRole("img");
        await plot.scrollIntoViewIfNeeded();
        const box = await plot.boundingBox();
        if (!box) throw new Error("plot has no box");
        const touch = await page.evaluate(() => matchMedia("(pointer: coarse)").matches);
        const tip = island.locator(".chart-tooltip");
        const vw = page.viewportSize()?.width ?? 0;
        const seen = new Set<string>();
        // Bar charts stack their rows: the first, middle and last row. Line and column charts run left to right: a
        // quarter, half and three quarters of the way across, mid-height.
        const rows = island.locator("[data-row]");
        const n = await rows.count();
        const spots: { fx: string; x: number; y: number }[] = [];
        if (n > 0) {
          for (const i of [...new Set([0, Math.floor(n / 2), n - 1])]) {
            const rb = await rows.nth(i).boundingBox();
            if (rb) spots.push({ fx: `row ${i}`, x: rb.x + rb.width * 0.5, y: rb.y + rb.height * 0.5 });
          }
        } else {
          for (const f of [0.25, 0.5, 0.75])
            spots.push({ fx: String(f), x: box.x + box.width * f, y: box.y + box.height * 0.5 });
        }
        for (const { fx, x, y } of spots) {
          if (touch) await page.touchscreen.tap(x, y);
          else await page.mouse.move(x, y);
          await expect(tip, `tooltip at ${fx}`).toBeVisible();
          const value = ((await tip.locator(".popover__value").first().textContent()) ?? "").trim();
          expect(props, `tooltip value "${value}" is one of the chart's own`).toContain(JSON.stringify(value));
          seen.add(value);
          const tb = await tip.boundingBox();
          expect(tb && tb.x >= -0.5 && tb.x + tb.width <= vw + 0.5, `tooltip at ${fx} on screen`).toBe(true);
        }
        expect(seen.size, "different places show different marks").toBeGreaterThan(1);
        const head = page.locator("article h1");
        const hb = await head.boundingBox();
        if (touch) {
          await head.scrollIntoViewIfNeeded();
          const hb2 = await head.boundingBox();
          await page.touchscreen.tap((hb2?.x ?? 0) + 4, (hb2?.y ?? 0) + 4);
        } else {
          await page.mouse.move((hb?.x ?? 0) + 4, (hb?.y ?? 0) + 4);
        }
        await expect(tip, touch ? "a tap outside closes it" : "leaving the plot closes it").toBeHidden();
      });

      test("the data table opens and closes by pointer", { tag: "@interaction" }, async ({ page }) => {
        await gotoPage(page, fixturePath(name));
        await hydrateAll(page);
        const figure = page.locator(`figure:has([id="${chart}-title"])`);
        const summary = figure.locator("summary", { hasText: "Show the data table" });
        test.skip((await summary.count()) === 0, "this chart shows its table without a toggle");
        const table = figure.locator("table");
        const touch = await page.evaluate(() => matchMedia("(pointer: coarse)").matches);
        await summary.scrollIntoViewIfNeeded();
        if (touch) await summary.tap();
        else await summary.click();
        await expect(table).toBeVisible();
        await expectNoSidewaysScroll(page);
        await expectInsideViewport(page);
        const sb = await summary.boundingBox();
        expect(sb && sb.height >= 24, "the toggle is a 24px target").toBe(true);
        if (touch) await summary.tap();
        else await summary.click();
        await expect(table).toBeHidden();
      });
    });
  }
}

// design/components.md "Decision": the decided rate as a figure "with the label … and the change in words: 'Unchanged',
// 'Cut by 25 basis points'". policy-decision passes `change: null` (page.oui), and its data.json has no derived change
// for the brief to offer, so the decision block shows the new rate and the previous one but never says it was raised.
test("FP-14 policy-decision: the decision states its change in words", async ({ page, browserName, theme }, info) => {
  test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
  test.fail(true, "FP-14: no change line in the decision (open)");
  await gotoPage(page, fixturePath("policy-decision"));
  await expect(page.locator(".policy-decision__change")).toHaveText(/^(Raised by|Cut by|Unchanged)/);
});
