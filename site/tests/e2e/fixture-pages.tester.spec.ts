// Component tester's browser checks on the seven fixture pages of #17 (news-component-testing; Development Plan 3.5):
// /fixtures/pages/<page>/, the bundles Plate rendered into pipeline/fixtures/pages/, hosted with the site's styles.
// These are the components in context: every page on every screen reads (no sideways scroll, nothing off screen,
// clipped or under 12px, targets at least 24px, the two typefaces), passes axe in both themes (system setting and
// data-theme) with a sound heading outline, reflows at 200% text and 200% zoom, still reads with the fonts blocked,
// ships JavaScript only for its chart islands and does not move once the fonts are in; nothing animates; forced
// colours and print keep the content. Then the reader's actions: every source popover by keyboard (Tab order, Enter,
// Space, Escape back to its trigger), click and tap, placed on screen; every chart's data table; the science
// photograph when it fails to load; the social card of every chart. The bundle's numbers are checked against
// data.json and the recorded sources in tests/unit/fixture-pages.tester.test.ts. Sign-off: pipeline/fixtures/SIGNOFF.md.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Locator, Page } from "@playwright/test";
import { SOCIAL, smallestTextPx, socialImage } from "../../scripts/social-image";
import { expectInsideViewport, expectNoClippedText, expectPopoverPlacement, panelFor } from "./components/primitives";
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

/** Each page and the charts on it (the statement names Plate gives their titles: `<chart>-title`). */
const PAGES: Record<string, string[]> = {
  earnings: ["profit", "costs"],
  explainer: ["chart"],
  "macro-release": ["rate"],
  "major-report": ["years"],
  "news-story": [],
  "policy-decision": ["path"],
  science: [],
};
const url = (page: string) => `/fixtures/pages/${page}/`;

/** Waits until every chart island on the page has hydrated. */
async function hydrateAll(page: Page): Promise<void> {
  const islands = page.locator("[data-island]");
  for (let i = 0; i < (await islands.count()); i++) {
    await islands.nth(i).scrollIntoViewIfNeeded();
    await expect(islands.nth(i).locator("[data-hydrated='true']")).toHaveCount(1);
  }
}

for (const [name, charts] of Object.entries(PAGES)) {
  const path = url(name);

  test.describe(`fixture page ${name}`, () => {
    test("reads at this screen size", async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      await expect(page.locator("article h1")).toHaveCount(1);
      await expectNoSidewaysScroll(page);
      await expectInsideViewport(page);
      await expectNoClippedText(page);
      await expectNoSmallText(page);
      await expectTargetSize(page);
      await expectDesignFonts(page);
    });

    test("no WCAG 2.2 AA violations in either theme, and a sound heading outline", { tag: "@a11y" }, async ({
      page,
      theme,
    }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      await expectTheme(page, theme);
      await expectAccessible(page);
      const other = theme === "light" ? "dark" : "light";
      await setTheme(page, other);
      await expectTheme(page, other);
      await expectAccessible(page);
      const levels = await page
        .locator("main :is(h1, h2, h3, h4, h5, h6)")
        .evaluateAll((hs) => hs.map((h) => Number(h.tagName[1])));
      expect(levels[0], "the outline opens with the headline").toBe(1);
      expect(levels.filter((l) => l === 1)).toHaveLength(1);
      for (let i = 1; i < levels.length; i++) {
        expect(levels[i] - levels[i - 1], `heading ${i} skips no level`).toBeLessThanOrEqual(1);
      }
    });

    test("reflows at 200% text and 200% zoom", { tag: "@zoom" }, async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      // Chart plots redraw their ticks for the room they have, so the words counted are everything else.
      const text = () =>
        page.locator("article").evaluate((a) => {
          const islands = [...a.querySelectorAll<HTMLElement>("[data-island]")];
          for (const el of islands) el.style.display = "none";
          // biome-ignore lint/performance/useDomNodeTextContent: innerText is the rendered text, which is what can be lost
          const t = (a as HTMLElement).innerText.replace(/\s+/g, " ");
          for (const el of islands) el.style.display = "";
          return t;
        });
      const words = await text();
      await setTextSize(page, 200);
      await expectNoSidewaysScroll(page);
      await expectInsideViewport(page);
      await expectNoClippedText(page);
      expect(await text(), "no content lost at 200% text").toBe(words);
      await setTextSize(page, 100);
      test.skip(!(await zoomTo200(page)), "below 640px wide, 200% zoom is the 320 project (400%)");
      await expectNoSidewaysScroll(page);
      await expectInsideViewport(page);
      await expectNoClippedText(page);
    });

    test("JavaScript only for chart islands, and no layout shift once fonts are in", async ({ page }) => {
      const scripts: string[] = [];
      page.on("request", (r) => {
        if (r.resourceType() === "script") scripts.push(r.url());
      });
      await gotoPage(page, path);
      const islands = await page.locator("[data-island]").count();
      expect(islands > 0, "islands exactly on the pages with charts").toBe(charts.length > 0);
      if (islands === 0) expect(scripts, "no JavaScript on a page without islands").toEqual([]);
      await hydrateAll(page);
      const shift = await watchLayoutShift(page);
      const total = await cumulativeLayoutShift(page);
      if (total !== null) {
        test.info().annotations.push({ type: "CLS since navigation, font swap included", description: String(total) });
        expect(await shift(), "layout shift after fonts loaded and islands hydrated").toBeLessThan(0.001);
      }
    });

    test.describe(() => {
      test.use({
        allowedConsoleErrors: [
          [/\/fonts\//, /^Failed to load resource/, /downloadable font/i],
          { scope: "test" },
        ] as never,
      });
      test("still reads with the web fonts blocked", async ({ page }) => {
        await page.route("**/fonts/**", (r) => r.abort());
        await page.goto(path);
        await hydrateAll(page);
        await expect(page.locator("article h1")).toBeVisible();
        await expectNoSidewaysScroll(page);
        await expectInsideViewport(page);
        await expectNoClippedText(page);
      });
    });

    test("nothing animates under reduced motion", async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      expect(await runningAnimations(page)).toEqual([]);
      expect(await longestMotionMs(page)).toBe(0);
    });

    test("nothing animates on load, transitions within 200 ms", { tag: "@motion" }, async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      expect(await runningAnimations(page)).toEqual([]);
      expect(await longestMotionMs(page)).toBeLessThanOrEqual(200);
    });

    test("forced colours keep every figure and pass axe", { tag: "@forced-colors" }, async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      expect(await page.evaluate(() => matchMedia("(forced-colors: active)").matches)).toBe(true);
      for (const chart of charts) await expect(page.locator(`[id="${chart}-title"]`)).toBeVisible();
      await expect(page.locator("article h1")).toBeVisible();
      for (const trigger of await page.locator("article .source-ref").all()) await expect(trigger).toBeVisible();
      await expectAccessible(page);
    });

    test("prints the article: headline, figures, sources; no popover open", { tag: "@print" }, async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      await page.emulateMedia({ media: "print" });
      expect(await page.evaluate(() => matchMedia("print").matches)).toBe(true);
      // design/layout.md, "Print": on white paper, charts in their light colours.
      expect(await page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toMatch(
        /rgba\(0, 0, 0, 0\)|transparent|rgb\(255, 255, 255\)/,
      );
      await expect(page.locator("article h1")).toBeVisible();
      await expect(page.locator(".article__sources")).toBeVisible();
      for (const chart of charts) await expect(page.locator(`[id="${chart}-title"]`)).toBeVisible();
      expect(await page.locator("[popover]:popover-open").count()).toBe(0);
      await expectNoSidewaysScroll(page);
    });

    test("every source popover opens by keyboard in reading order, sits on screen and closes to its trigger", {
      tag: "@interaction",
    }, async ({ page }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      const triggers = page.locator("article .source-ref[popovertarget]");
      const count = await triggers.count();
      // Tab reaches each trigger in document order (other focusable things may sit between them).
      await page.locator("body").focus();
      let seen = 0;
      for (let step = 0; step < 400 && seen < count; step++) {
        await page.keyboard.press("Tab");
        const focused = await page.evaluate(() => document.activeElement?.getAttribute("popovertarget") ?? null);
        if (focused === null) continue;
        expect(focused, `trigger ${seen} in reading order`).toBe(
          await triggers.nth(seen).getAttribute("popovertarget"),
        );
        const trigger = triggers.nth(seen);
        const panel = await panelFor(page, trigger);
        await page.keyboard.press(seen % 2 === 0 ? "Enter" : " ");
        await expect(panel).toBeVisible();
        await expectPopoverPlacement(page, trigger, panel);
        await page.keyboard.press("Escape");
        await expect(panel).toBeHidden();
        await expect(trigger).toBeFocused();
        seen++;
      }
      expect(seen, "every trigger reached by Tab").toBe(count);
    });

    test("source popovers open on click or tap and close on a second press", { tag: "@interaction" }, async ({
      page,
    }) => {
      await gotoPage(page, path);
      await hydrateAll(page);
      const triggers = await page.locator("article .source-ref[popovertarget]").all();
      const touch = await page.evaluate(() => matchMedia("(pointer: coarse)").matches);
      for (const trigger of triggers.slice(0, 3)) {
        await trigger.scrollIntoViewIfNeeded();
        const panel = await panelFor(page, trigger);
        if (touch) await trigger.tap();
        else await trigger.click();
        await expect(panel).toBeVisible();
        await expect(panel.locator(".popover__link")).toHaveAttribute("href", /^https:\/\//);
        if (touch) await trigger.tap();
        else await trigger.click();
        await expect(panel).toBeHidden();
      }
    });

    for (const chart of charts) {
      test(`chart ${chart}: named, sourced, and its data table opens`, { tag: "@interaction" }, async ({ page }) => {
        await gotoPage(page, path);
        await hydrateAll(page);
        const figure: Locator = page.locator(`figure:has([id="${chart}-title"])`);
        await expect(figure).toHaveAccessibleName(/\S/);
        await expect(figure.locator(".source-line, .text-source").first()).toContainText("Source");
        const table = figure.locator("table");
        await expect(table).toHaveCount(1);
        const summary = figure.locator("summary", { hasText: "Show the data table" });
        if ((await summary.count()) > 0) {
          await summary.focus();
          await page.keyboard.press("Enter");
          await expect(table).toBeVisible();
          await expectNoSidewaysScroll(page);
          await expectInsideViewport(page);
        } else {
          await expect(table).toBeVisible();
        }
        // The chart's own name for a screen reader holds its title.
        const title = ((await page.locator(`[id="${chart}-title"]`).textContent()) ?? "").trim();
        await expect(figure.locator("[role='img']").first()).toHaveAttribute("aria-label", new RegExp(escapeRe(title)));
      });

      test(`chart ${chart}: one tab stop, arrows and Home/End move a tooltip of its own values, Escape closes it`, {
        tag: "@interaction",
      }, async ({ page }) => {
        await gotoPage(page, path);
        await hydrateAll(page);
        const island = page.locator(`figure:has([id="${chart}-title"]) [data-island]`);
        const props = (await island.getAttribute("data-props")) ?? "";
        const plot = island.getByRole("img");
        await plot.focus();
        const tip = island.locator(".chart-tooltip");
        const vw = page.viewportSize()?.width ?? 0;
        for (const key of ["Home", "ArrowRight", "End"]) {
          await page.keyboard.press(key);
          await expect(tip).toBeVisible();
          const value = ((await tip.locator(".popover__value").first().textContent()) ?? "").trim();
          expect(props, `${key}: tooltip value "${value}" is one of the chart's own`).toContain(JSON.stringify(value));
          const tb = await tip.boundingBox();
          expect(tb && tb.x >= -0.5 && tb.x + tb.width <= vw + 0.5, `${key}: tooltip on screen`).toBe(true);
        }
        await page.keyboard.press("Escape");
        await expect(tip).toBeHidden();
        await page.keyboard.press("Tab");
        expect(await island.evaluate((el) => el.contains(document.activeElement)), "Tab leaves after one stop").toBe(
          false,
        );
      });
    }
  });
}

/** For a RegExp built from text. */
function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

test("FP-5 every chart island hydrates without a mismatch on every fixture page", async ({ page }) => {
  for (const name of Object.keys(PAGES)) {
    await gotoPage(page, url(name));
    await hydrateAll(page);
  }
});

test.describe("science photograph failure", () => {
  test.use({ allowedConsoleErrors: [[/fixtures\/images/, /Failed to load resource/], { scope: "test" }] as never });
  test("a blocked photograph keeps its frame and shows its alt text; the credit stays", async ({ page }) => {
    await page.route(/\/fixtures\/images\//, (route) => route.abort());
    await gotoPage(page, url("science"));
    const fig = page.locator("figure.image-figure").first();
    await expect(fig).toBeVisible();
    const frame = fig.locator(".image-frame");
    const box = await frame.boundingBox();
    expect(box?.height ?? 0, "the frame keeps its height").toBeGreaterThan(100);
    const alt = await fig.locator("img").getAttribute("alt");
    expect(alt, "the photograph has alt text").toMatch(/\S/);
    await expect(fig.locator(".image-figure__credit")).toBeVisible();
    await expectNoSidewaysScroll(page);
  });
});

test.describe("social cards", () => {
  for (const [name, charts] of Object.entries(PAGES)) {
    for (const chart of charts) {
      test(`${name} ${chart}: 1200 wide, light, no text under 20px`, async ({
        browser,
        browserName,
        theme,
        baseURL,
      }, info) => {
        test.skip(browserName !== "chromium" || theme !== "light" || info.project.use.viewport?.width !== 1440, "once");
        const { png, page } = await socialImage(browser, { base: baseURL as string, path: url(name), chart });
        const size = [png.readUInt32BE(16), png.readUInt32BE(20)];
        expect(size[0]).toBe(SOCIAL.width);
        expect([SOCIAL.height, SOCIAL.squareHeight]).toContain(size[1]);
        info.annotations.push({ type: "social card size", description: size.join("×") });
        await info.attach(`${name}-${chart}.png`, { body: png, contentType: "image/png" });
        const smallest = await smallestTextPx(page);
        expect(smallest.px, smallest.text).toBeGreaterThanOrEqual(SOCIAL.minTextPx);
        await expect(page.locator(".social-card__url")).toHaveText(`news.karthik.nz${url(name)}`);
        await page.context().close();
      });
    }
  }
});

// Re-test after fix round 2 (second tester): the fixed base (FP-6) in the browser, and the island version guard.
const BUNDLES = join(process.cwd(), "..", "pipeline", "fixtures", "pages");
const FIXED_BASE = "article .page-meta a, article .sources-panel__actions a";
const TOPIC_HREFS = new Set(
  Object.keys(PAGES).flatMap((p) =>
    (JSON.parse(readFileSync(join(BUNDLES, p, "page.json"), "utf8")).categories as string[]).map((c) => `/${c}`),
  ),
);
const LOCAL_HUBS = new Set(
  (
    JSON.parse(readFileSync(join(process.cwd(), "fixtures", "data", "normal", "items.json"), "utf8")) as {
      type: string;
      id: string;
    }[]
  )
    .filter((i) => i.type === "taxonomy_node")
    .map((i) => i.id),
);

test.describe("re-test: the fixed base", () => {
  for (const name of Object.keys(PAGES)) {
    test(`${name}: every link of the fixed base resolves on the site`, async ({ page }) => {
      await gotoPage(page, url(name));
      const hrefs = await page.locator(FIXED_BASE).evaluateAll((as) => as.map((a) => (a as HTMLAnchorElement).href));
      expect(hrefs.length, "byline, topics and actions").toBeGreaterThanOrEqual(7);
      const origin = new URL(page.url()).origin;
      for (const href of hrefs.filter((h) => h.startsWith(origin))) {
        const path = new URL(href).pathname;
        // A category hub renders from the data layer: the local build serves the fixture data set, whose taxonomy is
        // smaller than the production seed. Hubs it lacks are checked against the seed in the unit file (FP-7).
        if (TOPIC_HREFS.has(path) && !LOCAL_HUBS.has(path.slice(1))) {
          test.info().annotations.push({ type: "hub not in the local data set", description: path });
          continue;
        }
        const res = await page.request.get(href);
        expect(res.status(), href).toBeLessThan(400);
        if (path.endsWith("/index.md")) {
          expect(res.headers()["content-type"]).toMatch(/^text\/markdown/);
          // biome-ignore lint/performance/useDomNodeTextContent: the headline as read, without its closed popovers
          expect(await res.text()).toContain(`# ${(await page.locator("article h1").innerText()).trim()}`);
        }
        if (path.endsWith("/data.json")) {
          expect(res.headers()["content-type"]).toMatch(/^application\/json/);
          expect(await res.json()).toEqual(JSON.parse(readFileSync(join(BUNDLES, name, "data.json"), "utf8")));
        }
      }
    });

    test(`${name}: the fixed base's links take focus in reading order with a visible focus ring`, {
      tag: "@interaction",
    }, async ({ page, browserName }) => {
      await gotoPage(page, url(name));
      await hydrateAll(page);
      const expected = await page
        .locator(FIXED_BASE)
        .evaluateAll((as) => as.map((a) => (a as HTMLAnchorElement).textContent?.trim()));
      await page.locator("article h1").evaluate((h) => {
        h.setAttribute("tabindex", "-1");
        (h as HTMLElement).focus();
      });
      const focused = () =>
        page.evaluate(() => {
          const el = document.activeElement as HTMLElement | null;
          if (!el?.matches(".page-meta a, .sources-panel__actions a")) return null;
          const s = getComputedStyle(el);
          const ring = s.outlineStyle !== "none" && Number.parseFloat(s.outlineWidth) >= 2;
          return { text: el.textContent?.trim() ?? "", ring, visible: el.matches(":focus-visible") };
        });
      const seen: string[] = [];
      if (browserName === "webkit") {
        // Playwright's WebKit tabs to links with neither Tab nor Option+Tab (Safari's default), as in this repo's other
        // specs: after a key press (keyboard modality), each link is focused directly to check how it shows.
        await page.keyboard.press("Tab");
        for (const link of await page.locator(FIXED_BASE).all()) {
          await link.focus();
          const focus = await focused();
          expect(focus?.visible && focus.ring, `"${focus?.text}" shows a 2px focus ring`).toBe(true);
          seen.push(focus?.text ?? "");
        }
      }
      for (let step = 0; step < 400 && seen.length < expected.length; step++) {
        await page.keyboard.press("Tab");
        const focus = await focused();
        if (!focus) continue;
        expect(focus.visible && focus.ring, `"${focus.text}" shows a 2px focus ring`).toBe(true);
        seen.push(focus.text);
      }
      expect(seen).toEqual(expected);
    });

    test(`${name}: the byline and meta lines are Fira 13.5 in secondary ink, 3px apart`, async ({ page }) => {
      await gotoPage(page, url(name));
      const lines = page.locator("article .page-meta > .page-meta__line");
      await expect(lines).toHaveCount(3);
      const styles = await lines.evaluateAll((ls) => {
        const probe = document.createElement("span");
        probe.style.color = "var(--color-ink-2)";
        document.body.append(probe);
        const ink2 = getComputedStyle(probe).color;
        probe.remove();
        return ls.map((l, i) => {
          const s = getComputedStyle(l);
          const prev = i > 0 ? ls[i - 1].getBoundingClientRect().bottom : null;
          return {
            font: s.fontFamily.split(",")[0].replace(/"/g, "").trim(),
            size: s.fontSize,
            ink2: s.color === ink2,
            gap: prev === null ? null : Math.round(l.getBoundingClientRect().top - prev),
          };
        });
      });
      for (const s of styles) {
        expect(s.font).toBe("Fira Sans");
        expect(s.size).toBe("13.5px");
        expect(s.ink2, "secondary ink").toBe(true);
      }
      expect(styles.slice(1).map((s) => s.gap)).toEqual([3, 3]);
    });
  }
});

test.describe("re-test: the island version guard", () => {
  test("an island in an article another renderer version wrote stays as its server HTML, without errors", async ({
    page,
  }) => {
    await page.route("**/fixtures/pages/policy-decision/", async (route) => {
      const res = await route.fetch();
      const body = (await res.text()).replace(
        /data-renderer="news-renderer [\d.]+"/,
        'data-renderer="news-renderer 1.1.0"',
      );
      await route.fulfill({ response: res, body });
    });
    await gotoPage(page, url("policy-decision"));
    const island = page.locator("figure:has([id='path-title']) [data-island]");
    await island.scrollIntoViewIfNeeded();
    await page.waitForTimeout(500);
    await expect(island.locator("[data-hydrated='true']")).toHaveCount(0);
    await expect(island.locator("svg").first()).toBeVisible();
    await expect(page.locator("figure:has([id='path-title']) table")).toHaveCount(1);
    await expectNoSidewaysScroll(page);
  });
});

test.describe(() => {
  test("every fixture page loads and passes axe", { tag: "@smoke" }, async ({ page }) => {
    for (const name of Object.keys(PAGES)) {
      await gotoPage(page, url(name));
      await hydrateAll(page);
      await expectNoSidewaysScroll(page);
      await expectAccessible(page);
    }
  });
});
