// Fourth tester round on the seven fixture pages of #17 (news-component-testing): the page as readers get it, and the
// pointer paths the earlier rounds left to the keyboard. fixture-pages.tester.spec.ts tests each article inside the
// fixture layout (/fixtures/pages/<page>/). Readers get something else: the bundle's own index.html, stored in R2 and
// served at /<yyyy>/<mm>/<slug>/ with nothing added (ADR 0010), linking /shell/site.css and /shell/islands.js by fixed
// name. These tests serve each committed index.html byte for byte at an article URL of the local site, with its bundle
// files beside it, so the shell assets, the island script, the head and the relative links are the production ones.
// Then: chart tooltips on hover (mouse) and tap (touch), a tap outside closing them, and the data table opened by
// pointer. Sign-off: pipeline/fixtures/SIGNOFF.md, "Fourth round". The fifth round (after 0c45375) adds the "fifth round"
// tests: the site chrome the renderer now writes around the article, on every screen and against the SSR shell, and
// FP-12 to FP-14 as readers get them ("Fifth round").
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import type { Locator, Page } from "@playwright/test";
import { RENDERER_VERSION } from "../../src/renderer/version";
import { expectInsideViewport, expectNoClippedText, tokenRgb } from "./components/primitives";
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
  longestMotionMs,
  runningAnimations,
  setTextSize,
  setTheme,
  test,
  watchLayoutShift,
  zoomTo200,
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

for (const [name, charts] of Object.entries(PAGES)) {
  // charts.md "Tables as charts": numbers right-aligned in tabular figures; wide tables scroll sideways with the first
  // column fixed. A table of two or three columns is not wide: the earlier rounds' checks skip anything inside a
  // scrolling box, so a column head set on one line (DataTable.css: `.is-number { white-space: nowrap }`, which the
  // head cells carry too) pushed the figures out of view unseen. At 1440 the explainer's table shows "337.5" for
  // 337.511, its last digits under the scroller's edge; on phones no figure of either page's tables is in view.
  // FP-13, fixed: only the figure cells stay on one line, the heads wrap.
  test(`${name}: every figure of a data table of up to three columns is in view without scrolling the table`, async ({
    page,
  }) => {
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
    // FP-11, fixed: the renderer writes the chrome around the article (ADR 0010, "Article chrome"). Structure, not
    // screen size: checked once per page.
    test("FP-11 the stored article page carries the site chrome: skip link, masthead, footer", async ({
      page,
      browserName,
      theme,
    }, info) => {
      test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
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
    // 0.001 when the same two preloads are put into the stored head. FP-12, fixed: the renderer writes them
    // (SHELL_ASSETS.preloadFonts). Structure: checked once per page.
    test("FP-12 the stored head preloads the web fonts the fixture layout preloads", async ({
      page,
      browserName,
      theme,
    }, info) => {
      test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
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

// Fifth round (fix commit 0c45375): the chrome the renderer now writes around every stored article (FP-11), tested on
// every screen, in both themes, in print, forced colours and motion, against design/components.md ("Masthead", "Skip
// link", "Footer"), layout.md ("Article page", "Print") and accessibility.md ("Structure", "Keyboard and focus"); and
// against the SSR shell (views/Shell.astro), which renders the same components, so the two never drift apart.
const SECTION_LABELS = ["Tech", "Business", "Finance", "Economy", "Science"];
const FOOTER_LABELS = [
  "How pages are made",
  "Glossary",
  "Data access and MCP",
  "RSS feeds",
  "Report an error",
  "Privacy",
];
/** The section each page's primary category belongs to (meta.json `categories[0]`, top level). */
const CURRENT: Record<string, string> = {
  earnings: "Finance",
  explainer: "Economy",
  "macro-release": "Economy",
  "major-report": "Economy",
  "news-story": "Economy",
  "policy-decision": "Economy",
  science: "Science",
};
/** An SSR page on the shell: the Finance hub. */
const SSR_PAGE = "/finance";

/** Boxes of the chrome's parts, the footer's relative to the footer's top (its place depends on the article). */
const chromeGeometry = (page: Page) =>
  page.evaluate(() => {
    const r = (el: Element | null) => {
      const b = el?.getBoundingClientRect();
      return b ? [b.x, b.y + window.scrollY, b.width, b.height].map((n) => Math.round(n * 2) / 2) : null;
    };
    const footer = document.querySelector("footer.site-footer");
    const top = (footer?.getBoundingClientRect().y ?? 0) + window.scrollY;
    // Relative to the footer's top from the raw boxes, so a sub-pixel footer position does not round differently.
    const rel = (el: Element | null) => {
      const b = el?.getBoundingClientRect();
      return b ? [b.x, b.y + window.scrollY - top, b.width, b.height].map((n) => Math.round(n * 2) / 2) : null;
    };
    return {
      masthead: r(document.querySelector("header.masthead")),
      wordmark: r(document.querySelector(".masthead__wordmark")),
      links: [...document.querySelectorAll(".masthead__link")].map((a) => [a.textContent, r(a)]),
      search: r(document.querySelector(".masthead__search")),
      footer: [r(footer)?.[0], r(footer)?.[2], r(footer)?.[3]],
      footerLinks: [...document.querySelectorAll(".site-footer a")].map((a) => [a.textContent, rel(a)]),
    };
  });

for (const name of Object.keys(PAGES)) {
  test.describe(`fifth round: stored chrome ${name}`, () => {
    test.beforeEach(async ({ page }) => serveBundle(page, name));

    test("skip link, landmarks, masthead and footer as the spec draws them at this screen size", async ({
      page,
      theme,
      browserName,
    }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      // accessibility.md "Structure": header (masthead), nav, main, footer; one of each top-level landmark.
      await expect(page.getByRole("banner")).toHaveCount(1);
      await expect(page.getByRole("main")).toHaveCount(1);
      await expect(page.getByRole("contentinfo")).toHaveCount(1);
      await expect(page.getByRole("navigation", { name: "Sections" })).toHaveCount(1);
      await expect(page.getByRole("navigation", { name: "About this site" })).toHaveCount(1);
      await expect(page.locator("h1")).toHaveCount(1);

      // components.md "Skip link": hidden until focused, the first focusable element, then top left on ink.
      const skip = page.locator(".skip-link");
      const hidden = await skip.boundingBox();
      expect(hidden && hidden.y + hidden.height <= 0.5, "off screen until focused").toBe(true);
      await page.keyboard.press("Tab");
      // Playwright's WebKit never tabs to links (Safari's default), as in this repo's other specs: focus it directly.
      if (browserName === "webkit") await skip.focus();
      await expect(page.locator(":focus")).toHaveText("Skip to content");
      const shown = await skip.boundingBox();
      expect(shown && shown.x <= 0.5 && shown.y <= 0.5 && shown.height >= 24, "top left, 24px target").toBe(true);
      await expect(skip).toHaveCSS("background-color", tokenRgb("--color-ink", theme));
      await expect(skip).toHaveCSS("color", tokenRgb("--color-paper", theme));
      await expect(skip).toHaveCSS("outline-color", tokenRgb("--color-focus", theme));
      // Following it moves the reading position into main: the next Tab lands inside the article, not the masthead.
      await page.keyboard.press("Enter");
      expect(new URL(page.url()).hash).toBe("#main");
      // In WebKit the next Tab skips links, so on a page with no button in the article it leaves main.
      if (browserName !== "webkit") {
        await page.keyboard.press("Tab");
        expect(await page.evaluate(() => !!document.activeElement?.closest("main"))).toBe(true);
      }

      // components.md "Masthead": wordmark, the five sections, Search; the page's section marked with a 2px crimson
      // underline, the others none; a hairline underneath.
      const links = page.locator(".masthead__link");
      expect(await links.allTextContents()).toEqual(SECTION_LABELS);
      await expect(page.locator('.masthead__link[aria-current="page"]')).toHaveText(CURRENT[name]);
      for (const l of await links.all()) {
        const current = (await l.getAttribute("aria-current")) === "page";
        await expect(l).toHaveCSS("border-bottom-width", "2px");
        await expect(l).toHaveCSS(
          "border-bottom-color",
          current ? tokenRgb("--color-brand", theme) : "rgba(0, 0, 0, 0)",
        );
        await expect(l).toHaveCSS("color", tokenRgb("--color-ink", theme));
      }
      await expect(page.locator(".masthead__wordmark")).toHaveCSS("color", tokenRgb("--color-brand", theme));
      await expect(page.locator(".masthead__search")).toHaveCSS("color", tokenRgb("--color-ink-2", theme));
      await expect(page.locator("header.masthead")).toHaveCSS("border-bottom-width", "1px");
      await expect(page.locator("header.masthead")).toHaveCSS("border-bottom-color", tokenRgb("--color-rule", theme));
      await expect(page.locator(".masthead__inner")).toHaveCSS("padding-top", "16px");
      await expect(page.locator(".masthead__inner")).toHaveCSS("padding-bottom", "14px");

      // One row from 600px; on phones the links wrap to a row of their own under the wordmark. Never overlapping.
      const vw = page.viewportSize()?.width ?? 0;
      const word = await page.locator(".masthead__wordmark").boundingBox();
      const nav = await page.locator(".masthead__nav").boundingBox();
      const search = await page.locator(".masthead__search").boundingBox();
      if (!word || !nav || !search) throw new Error("masthead parts have no box");
      if (vw < 600)
        expect(nav.y, "links under the wordmark on phones").toBeGreaterThanOrEqual(word.y + word.height - 0.5);
      else {
        expect(nav.y, "one row").toBeLessThan(word.y + word.height);
        expect(nav.x, "links after the wordmark").toBeGreaterThanOrEqual(word.x + word.width);
        expect(search.x, "Search after the links").toBeGreaterThanOrEqual(nav.x + nav.width - 0.5);
      }
      const boxes = await links.evaluateAll((ls) => ls.map((l) => l.getBoundingClientRect().toJSON()));
      for (let i = 1; i < boxes.length; i++) {
        const [a, b] = [boxes[i - 1], boxes[i]];
        const apart = b.left >= a.right - 0.5 || b.top >= a.bottom - 0.5;
        expect(apart, `${SECTION_LABELS[i - 1]} and ${SECTION_LABELS[i]} do not overlap`).toBe(true);
      }

      // components.md "Footer": the wash band with a hairline on top, the six links, the three notes.
      const footer = page.locator("footer.site-footer");
      await expect(footer).toHaveCSS("background-color", tokenRgb("--color-wash", theme));
      await expect(footer).toHaveCSS("border-top-width", "1px");
      expect(await page.locator(".site-footer__links a").allTextContents()).toEqual(FOOTER_LABELS);
      await expect(page.locator(".site-footer__notes p")).toHaveCount(3);
      // layout.md: 72px of page before the footer.
      await expect(page.locator("main")).toHaveCSS("padding-bottom", "72px");

      // The chrome reads at this size too: the shared checks look inside main only.
      for (const scope of [page.locator("header.masthead"), footer]) {
        await expectInsideViewport(page, scope);
        await expectNoClippedText(page, scope);
        await expectNoSmallText(page, 12, scope);
        await expectDesignFonts(page, scope);
      }
      await expectNoSidewaysScroll(page);
      await expectTargetSize(page);
    });

    test("every chrome link takes focus in order with the 2px focus ring", async ({ page, theme, browserName }) => {
      test.skip(browserName === "webkit", "WebKit does not tab to links by default");
      await gotoPage(page, articlePath(name));
      const want = ["Skip to content", "News", ...SECTION_LABELS, "Search"];
      const got: string[] = [];
      for (const _ of want) {
        await page.keyboard.press("Tab");
        const f = page.locator(":focus");
        got.push(((await f.textContent()) ?? "").trim());
        await expect(f).toHaveCSS("outline-style", "solid");
        await expect(f).toHaveCSS("outline-width", "2px");
        await expect(f).toHaveCSS("outline-color", tokenRgb("--color-focus", theme));
      }
      expect(got).toEqual(want);
      // The footer's links come last, after the article's own.
      await page.locator(".site-footer__wordmark").focus();
      for (const label of FOOTER_LABELS) {
        await page.keyboard.press("Tab");
        await expect(page.locator(":focus")).toHaveText(label);
        await expect(page.locator(":focus")).toHaveCSS("outline-color", tokenRgb("--color-focus", theme));
      }
    });

    test("the stored chrome sits exactly where the SSR shell's does at this screen size", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      const stored = await chromeGeometry(page);
      // A second tab, so leaving the stored page does not abort its favicon request (the console guard counts it).
      const shell = await page.context().newPage();
      await gotoPage(shell, SSR_PAGE);
      const ssr = await chromeGeometry(shell);
      await shell.close();
      expect(
        stored.links.map(([t]) => t),
        "same sections on both",
      ).toEqual(ssr.links.map(([t]) => t));
      expect(stored).toEqual(ssr);
    });

    test("reflows with its chrome at 200% text and 200% zoom, as stored", { tag: "@zoom" }, async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      const chrome = () =>
        page.evaluate(() =>
          [...document.querySelectorAll<HTMLElement>("header.masthead, footer.site-footer")]
            // biome-ignore lint/performance/useDomNodeTextContent: innerText is the rendered text, which is what can be lost
            .map((e) => e.innerText.replace(/\s+/g, " ").trim())
            .join(" | "),
        );
      const words = await chrome();
      await setTextSize(page, 200);
      await expectNoSidewaysScroll(page);
      for (const s of ["header.masthead", "footer.site-footer", "main"]) {
        await expectInsideViewport(page, page.locator(s));
        await expectNoClippedText(page, page.locator(s));
      }
      expect(await chrome(), "no chrome lost at 200% text").toBe(words);
      await setTextSize(page, 100);
      test.skip(!(await zoomTo200(page)), "below 640px wide, 200% zoom is the 320 project (400%)");
      await expectNoSidewaysScroll(page);
      for (const s of ["header.masthead", "footer.site-footer", "main"]) {
        await expectInsideViewport(page, page.locator(s));
        await expectNoClippedText(page, page.locator(s));
      }
    });

    test("FP-12 shifts less than 0.1 while its fonts load, at this screen size (Chromium)", async ({
      page,
      browserName,
    }) => {
      test.skip(browserName !== "chromium", "the layout-shift API is Chromium's");
      // FP-17 (closed): at 600 the masthead's links were set in a fallback face while the preloaded Literata wordmark
      // was already in; the row was too wide, the links wrapped to a second row, and the page moved up 27px when Fira
      // Sans 500 arrived. The stored head now preloads Fira Sans 500 too.
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await page.waitForTimeout(300);
      const total = await cumulativeLayoutShift(page);
      test.info().annotations.push({ type: "CLS since navigation, as stored", description: String(total) });
      expect(total ?? 0).toBeLessThan(0.1);
    });

    test("FP-13 every column head of its data tables shows in full, as stored", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      for (const d of await page.locator("figure details").all()) await d.evaluate((el) => el.setAttribute("open", ""));
      const heads = await page.locator(".data-table__scroll").evaluateAll((ss) =>
        ss.flatMap((s) => {
          const box = s.getBoundingClientRect();
          const cols = s.querySelectorAll("thead tr:last-child th").length;
          if (cols > 3) return [];
          return [...s.querySelectorAll<HTMLElement>("thead th")]
            .filter((th) => {
              const r = th.getBoundingClientRect();
              return th.scrollWidth > th.clientWidth + 1 || r.left < box.left - 0.5 || r.right > box.right + 0.5;
            })
            .map((th) => (th.textContent ?? "").slice(0, 40));
        }),
      );
      expect(heads, "column heads cut or out of view").toEqual([]);
    });

    test("nothing in the chrome or the article animates on load, as stored", async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      expect(await runningAnimations(page)).toEqual([]);
      expect(await longestMotionMs(page), "reduced motion: no transition at all").toBe(0);
    });

    test("motion allowed: still nothing on load, transitions within 200 ms, as stored", { tag: "@motion" }, async ({
      page,
    }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await page.keyboard.press("Tab"); // the skip link's reveal is the chrome's one reader-driven change
      expect(await runningAnimations(page)).toEqual([]);
      expect(await longestMotionMs(page)).toBeLessThanOrEqual(200);
    });

    test("forced colours: the chrome stays visible, the focused skip link reads, axe passes", {
      tag: "@forced-colors",
    }, async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      expect(await page.evaluate(() => matchMedia("(forced-colors: active)").matches)).toBe(true);
      for (const label of [...SECTION_LABELS, "Search"])
        await expect(page.locator("header.masthead").getByRole("link", { name: label })).toBeVisible();
      await expect(page.locator(".site-footer__wordmark")).toBeVisible();
      await expectAccessible(page);
      // The focused skip link, from the colours the browser actually paints (axe-core reads the authored paper-on-ink
      // pair under emulated forced colours and reports 1.1:1, a false positive: the screenshot shows LinkText on
      // Canvas with a CanvasText border).
      await page.keyboard.press("Tab");
      const skip = page.locator(".skip-link");
      await expect(skip).toBeVisible();
      await expect(skip).toHaveCSS("border-top-width", "1px");
      const ratio = await skip.evaluate((el) => {
        const lum = (c: string) => {
          const [r, g, b] = (c.match(/\d+(\.\d+)?/g) ?? []).slice(0, 3).map((v) => {
            const x = Number(v) / 255;
            return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
          });
          return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
        };
        const s = getComputedStyle(el);
        const [a, b] = [lum(s.color), lum(s.backgroundColor)].sort((x, y) => y - x);
        return ((a ?? 0) + 0.05) / ((b ?? 0) + 0.05);
      });
      expect(ratio, "skip link text against its painted background").toBeGreaterThanOrEqual(4.5);
    });

    // components.md "Masthead": the current section is the one with the underline. Masthead.css maps the current
    // underline to LinkText under forced colours and the others' to Canvas, which forced colours would otherwise
    // turn into LinkText too (FP-16, closed).
    test("FP-16 forced colours: only the current section is underlined", { tag: "@forced-colors" }, async ({
      page,
    }) => {
      await gotoPage(page, articlePath(name));
      const borders = await page
        .locator(".masthead__link")
        .evaluateAll((ls) =>
          ls.map((l) => [l.getAttribute("aria-current") === "page", getComputedStyle(l).borderBottomColor] as const),
        );
      const current = borders.find(([c]) => c)?.[1];
      const pageBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      for (const [isCurrent, colour] of borders) {
        if (isCurrent) expect(colour).not.toBe(pageBg);
        else expect([pageBg, "rgba(0, 0, 0, 0)"], "no underline on other sections").toContain(colour);
      }
      expect(current).toBeDefined();
    });

    test("prints with the wordmark but without navigation, search, skip link or footer links", {
      tag: "@print",
    }, async ({ page }) => {
      await gotoPage(page, articlePath(name));
      await hydrateAll(page);
      await page.emulateMedia({ media: "print" });
      // layout.md "Print": hide masthead navigation, search and the footer links; keep the wordmark.
      await expect(page.locator(".masthead__wordmark")).toBeVisible();
      await expect(page.locator(".masthead__nav")).toBeHidden();
      await expect(page.locator(".masthead__search")).toBeHidden();
      await expect(page.locator(".skip-link")).toBeHidden();
      await expect(page.locator(".site-footer__links")).toBeHidden();
      await expect(page.locator("article h1")).toBeVisible();
    });
  });
}

// The chrome's links are the same on every stored page: each must answer on the site. Locally the fixture taxonomy
// has all five sections; the production seed's gap is tested in tests/unit/article-chrome.tester.test.ts (FP-15).
test("fifth round: every link of the stored chrome answers on the site", async ({ page, browserName, theme }, info) => {
  test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
  await serveBundle(page, "earnings");
  await gotoPage(page, articlePath("earnings"));
  const hrefs = await page
    .locator("header.masthead a[href], footer.site-footer a[href]")
    .evaluateAll((as) => as.map((a) => (a as HTMLAnchorElement).href));
  expect(hrefs.length).toBe(1 + 5 + 1 + 1 + 6);
  for (const href of new Set(hrefs)) {
    const res = await page.request.get(href);
    expect(res.status(), href).toBe(200);
  }
});

// FP-14 as readers get it: the change's words and size, the size cited to a derived point computed by code from the two
// rates the decision shows (data.json), never typed.
test("FP-14 policy-decision as stored: 'Raised by 0.25 points', cited to the pp_change of the two rates it shows", async ({
  page,
  browserName,
  theme,
}, info) => {
  test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
  await serveBundle(page, "policy-decision");
  await gotoPage(page, articlePath("policy-decision"));
  const change = page.locator(".policy-decision__change");
  await expect(change).toHaveText("Raised by 0.25 points");
  const ref = await change.locator(".cited").getAttribute("data-ref");
  const data = JSON.parse(readFileSync(join(BUNDLES, "policy-decision", "data.json"), "utf8"));
  const derived = data.derived[ref ?? ""];
  expect(derived.formula).toBe("pp_change");
  expect(derived.unit).toBe("Percentage points");
  const [now, before] = derived.inputs.map((id: string) => data.points[id]);
  expect(Number(now.value) - Number(before.value)).toBeCloseTo(Number(derived.value), 10);
  expect(now.series ?? now.locator.series).toBe(before.series ?? before.locator.series);
  // The inputs are the figures the block shows: the decided rate and "Previous rate".
  const shown = await page
    .locator(".policy-decision [data-ref]")
    .evaluateAll((es) => es.map((e) => e.getAttribute("data-ref")));
  expect(shown).toEqual(expect.arrayContaining(derived.inputs));
});

// design/components.md "Decision": the decided rate as a figure "with the label … and the change in words: 'Unchanged',
// 'Cut by 25 basis points'". policy-decision passed `change: null` and its data.json had no derived change for the
// brief to offer (FP-14). Fixed: Fixer derives the change from the rate it replaced (the Ledger's `Replaced` guard),
// the brief offers it and the Copy passes it.
test("FP-14 policy-decision: the decision states its change in words", async ({ page, browserName, theme }, info) => {
  test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
  await gotoPage(page, fixturePath("policy-decision"));
  await expect(page.locator(".policy-decision__change")).toHaveText(/^(Raised by|Cut by|Unchanged)/);
});
