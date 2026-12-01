// Component tester's browser checks for PR #131 (news-component-testing, scoped to what changed): the signed key
// figure (KeyFigure/edge-cases alone, macro-release in context) and the replaced scale word (ChoroplethMap/edge-cases)
// on every screen, both themes and three engines: shown text, ink colour, the sign never parted from its digits,
// nothing clipped or sideways, the popover's name, click/Enter opens and Escape closes, axe, 200% text, forced
// colours, print, and the islands of all seven fixture pages hydrate without a console error at 1.2.3.
import {
  expect,
  expectAccessible,
  expectNoSidewaysScroll,
  expectNoSmallText,
  gotoPage,
  setTextSize,
  test,
} from "../fixtures";
import { expectInsideViewport, expectNoClippedText, panelFor, tokenRgb } from "./primitives";

type Page = import("@playwright/test").Page;
type Locator = import("@playwright/test").Locator;

const MINUS = "−";
const FLOATING = "[popover], .popover--tooltip";

const SIGNED = [
  {
    path: "/fixtures/components/KeyFigure/edge-cases/",
    figures: ["+2.0%", `${MINUS}7.7%`, `${MINUS}1.9 points`],
  },
  { path: "/fixtures/pages/macro-release/", figures: ["+0.1%", "+0.6%"] },
];
const SEVEN = ["earnings", "explainer", "macro-release", "major-report", "news-story", "policy-decision", "science"];

async function hydrateAll(page: Page): Promise<void> {
  const islands = page.locator("[data-island]");
  for (let i = 0; i < (await islands.count()); i++) {
    if (!(await islands.nth(i).isVisible())) continue;
    await islands.nth(i).scrollIntoViewIfNeeded();
    await expect(islands.nth(i).locator("[data-hydrated='true']")).toHaveCount(1);
  }
}

const trigger = (page: Page, text: string): Locator =>
  page.locator(".key-figure__figure button.source-ref", { hasText: new RegExp(`^${text.replace(/[+.%]/g, "\\$&")}$`) });

/** The sign and the first digit after it sit on the same line (overflow-wrap: anywhere could part them). */
async function signStaysWithDigits(el: Locator): Promise<void> {
  const same = await el.evaluate((node) => {
    const text = node.firstChild;
    if (!text || text.nodeType !== Node.TEXT_NODE) return false;
    const rect = (i: number) => {
      const r = document.createRange();
      r.setStart(text, i);
      r.setEnd(text, i + 1);
      return r.getBoundingClientRect();
    };
    return Math.abs(rect(0).top - rect(1).top) < 2;
  });
  expect(same).toBe(true);
}

for (const { path, figures } of SIGNED) {
  test(`${path}: signed figures shown in ink, sign kept with its digits, nothing clipped`, async ({ page, theme }) => {
    await gotoPage(page, path);
    await hydrateAll(page);
    for (const f of figures) {
      const t = trigger(page, f);
      await expect(t).toHaveCount(1);
      await expect(t).toBeVisible();
      await expect(t).toHaveAccessibleName(f);
      // Ink, like every figure: never the brand crimson for a fall, never another colour for a rise.
      await expect(t).toHaveCSS("color", tokenRgb("--color-ink", theme));
      await signStaysWithDigits(t);
    }
    await expectNoSidewaysScroll(page);
    await expectInsideViewport(page, page.locator("main"), FLOATING);
    await expectNoClippedText(page);
    await expectNoSmallText(page, 12, page.locator("main"));
    await expectAccessible(page, { include: ".key-figure" });
  });

  test(`${path}: a signed figure's popover opens on click and Enter, is named for it, closes on Escape`, {
    tag: "@interaction",
  }, async ({ page }) => {
    await gotoPage(page, path);
    await hydrateAll(page);
    for (const f of figures) {
      const t = trigger(page, f);
      const panel = await panelFor(page, t);
      await t.click();
      await expect(panel).toBeVisible();
      await expect(panel).toHaveAccessibleName(`Source for ${f}`);
      await page.keyboard.press("Escape");
      await expect(panel).toBeHidden();
      await t.focus();
      await page.keyboard.press("Enter");
      await expect(panel).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(panel).toBeHidden();
    }
  });

  test(`${path}: 200% text keeps every signed figure whole and the page unscrolled sideways`, {
    tag: "@zoom",
  }, async ({ page }) => {
    await gotoPage(page, path);
    await hydrateAll(page);
    await setTextSize(page, 200);
    for (const f of figures) {
      await expect(trigger(page, f)).toBeVisible();
      await signStaysWithDigits(trigger(page, f));
    }
    await expectNoSidewaysScroll(page);
    await expectNoClippedText(page);
  });

  test(`${path}: forced colours keep the sign in the text`, { tag: "@forced-colors" }, async ({ page }) => {
    await gotoPage(page, path);
    for (const f of figures) await expect(trigger(page, f)).toBeVisible();
    await expectAccessible(page, { include: ".key-figure" });
  });

  test(`${path}: prints the signed figures`, { tag: "@print" }, async ({ page }) => {
    await gotoPage(page, path);
    await page.emulateMedia({ media: "print" });
    for (const f of figures) await expect(trigger(page, f)).toBeVisible();
  });
}

test("ChoroplethMap/edge-cases: the sizes map's subtitle names trn, whole on screen, over trn legend edges", async ({
  page,
}) => {
  await gotoPage(page, "/fixtures/components/ChoroplethMap/edge-cases/");
  await hydrateAll(page);
  const fig = page.locator('figure:has([id="sizes-title"])');
  const subtitle = fig.locator(".figure-frame__subtitle");
  await expect(subtitle).toHaveText("Synthetic amounts, 2024, US$ trn");
  await expect(subtitle).toBeVisible();
  await expectNoClippedText(page, fig);
  await expectNoSidewaysScroll(page);
});

test("the seven fixture pages at 1.2.3: every visible island hydrates, no console error", async ({ page }) => {
  test.setTimeout(180_000);
  for (const name of SEVEN) {
    await gotoPage(page, `/fixtures/pages/${name}/`);
    // The island version guard hydrates only an article the running renderer wrote: all seven are 1.2.3.
    await expect(page.locator('[data-renderer="news-renderer 1.2.3"]').first()).toBeAttached();
    await hydrateAll(page);
  }
});
