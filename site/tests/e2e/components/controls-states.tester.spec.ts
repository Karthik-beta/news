// Tester (#11, controls and states): two checks the builder's and the first tester's specs leave implicit.
// 1. Loading, watched over time: when a list goes busy, the old results drop to 50% at once and stay there, and
//    nothing that could be a spinner shows at any point in the first 400 ms (design/components.md, "Loading": no
//    spinner longer than 300 ms; LoadingRegion uses none at all).
// 2. Form tap targets under touch emulation: the project really emulates a touch screen (coarse pointer), and
//    every target in each form gallery is at least 24px; a tap on a field's label focuses the field.
import { expect, expectTargetSize, gotoPage, test, visitEach } from "../fixtures";
import { fixtureCase, galleryPath } from "./primitives";

test("loading: from the moment a list goes busy, its results sit at 50% and no spinner shows over 400 ms", {
  tag: ["@smoke", "@interaction"],
}, async ({ page }) => {
  await gotoPage(page, galleryPath("LoadingRegion"));
  const content = fixtureCase(page, "results shown").locator(".loading-region__content");
  await expect(content).not.toHaveAttribute("aria-busy");
  // What the island does when a new search starts: the same attributes React renders for busy={true}.
  const samples = await content.evaluate(async (el) => {
    el.setAttribute("aria-busy", "true");
    el.setAttribute("inert", "");
    const out: { t: number; opacity: string; moving: number; spinners: number }[] = [];
    const start = performance.now();
    for (;;) {
      const t = performance.now() - start;
      out.push({
        t: Math.round(t),
        opacity: getComputedStyle(el).opacity,
        moving: document.getAnimations().filter((a) => a.playState === "running").length,
        spinners: document.querySelectorAll(
          '[role="progressbar"], progress, [class*="spinner" i], [class*="skeleton" i], svg animate, svg animateTransform',
        ).length,
      });
      if (t >= 400) break;
      await new Promise((r) => requestAnimationFrame(r));
    }
    return out;
  });
  expect(samples.length, "sampled every frame").toBeGreaterThan(5);
  expect(samples.at(-1)?.t ?? 0, "watched for 400 ms").toBeGreaterThanOrEqual(400);
  expect(
    samples.filter((s) => s.opacity !== "0.5"),
    "50% from the first frame",
  ).toEqual([]);
  expect(
    samples.filter((s) => s.moving > 0 || s.spinners > 0),
    "no spinner, nothing moving",
  ).toEqual([]);
});

const FORMS = ["TextField", "TextArea", "Select", "Checkbox", "SearchField", "Button", "ReportForm"];

test("form galleries under touch emulation: a coarse pointer, every target at least 24px", {
  tag: ["@smoke", "@interaction"],
}, async ({ page, hasTouch }) => {
  test.skip(!hasTouch, "touch screens only");
  await visitEach(page, FORMS, async (page, name) => {
    await gotoPage(page, galleryPath(name));
    expect(await page.evaluate(() => matchMedia("(pointer: coarse)").matches), `${name}: touch emulated`).toBe(true);
    await expectTargetSize(page);
    // Each text field, select and checkbox itself, not only the links and buttons, is a 24px target.
    const small = await page
      .locator("main")
      .locator("input:not([type=hidden]), select, textarea")
      .evaluateAll((els) =>
        els
          .filter((el) => !el.closest("[aria-hidden=true]"))
          .map((el) => ({ id: el.id || el.getAttribute("name"), r: el.getBoundingClientRect() }))
          .filter(({ r }) => r.width < 24 || r.height < 24)
          .map(({ id, r }) => `${id} ${Math.round(r.width)}x${Math.round(r.height)}`),
      );
    expect(small, name).toEqual([]);
  });
});

test("report form under touch: a tap on each field's label puts the focus in the field", {
  tag: ["@smoke", "@interaction"],
}, async ({ page, hasTouch }) => {
  test.skip(!hasTouch, "touch screens only");
  await gotoPage(page, galleryPath("ReportForm"));
  const form = fixtureCase(page, "with errors after sending");
  for (const id of ["report-what", "report-where", "report-email"]) {
    await form.locator(`label[for=${id}]`).tap();
    await expect(page.locator(`#${id}`)).toBeFocused();
  }
});
