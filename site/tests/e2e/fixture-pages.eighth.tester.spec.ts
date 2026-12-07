// Eighth tester round on the fixture pages of #17 (pipeline/fixtures/SIGNOFF.md, "Eighth round"): the FP-19 and FP-20
// fixes in the shared x-label plan (ChartFigure/scale.ts `lastFrom`, `tightLabels`; plot.tsx `is-tight-ends`;
// ChartFigure.css). Measured as drawn:
//   E8-1  FP-19: the StepLineChart edge fixture's two dates, every 2px from 300 to 600px at 100% text and from 600 to
//         700px at 200% text. The last date shows on every plot of at least 22em; where it does not (the accepted
//         gap below 22em) the plot is under 22em, and the first and last never meet. The gap is recorded per run.
//   E8-2  FP-20: a tight axis of just the first and last (`is-tight-ends`) at 150% and 200% text on phones: whole
//         words, no overlap, each label over its own stop, nothing outside the axis or past what follows it.
//   E8-3  the two-row layout only when needed: labels that fit side by side whole share one row (policy-decision's
//         "2023" and "2026"); ones that do not (SmallMultiples' "fiscal 2020" and "fiscal 2024" at 360) take two,
//         the last right-aligned to its stop.
import type { Page } from "@playwright/test";
import { expect, gotoPage, setTextSize, test } from "./fixtures";

const settle = (page: Page) =>
  page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
const width = (page: Page) => page.viewportSize()?.width ?? 0;

interface Shown {
  t: string;
  left: number;
  right: number;
  top: number;
  bottom: number;
  anchor: number;
  lines: number;
  words: number;
}
interface Axis {
  chart: string;
  display: string;
  plotEm: number;
  top: number;
  bottom: number;
  left: number;
  right: number;
  nextTop: number | null;
  all: number;
  firstShown: boolean;
  lastShown: boolean;
  shown: Shown[];
}

/** Every x axis on the page as drawn: its labels' boxes, line counts and stops, and the plot's width in em. */
const measure = (page: Page): Promise<Axis[]> =>
  page.locator(".chart-plot__x").evaluateAll((list) =>
    list.map((axis, n) => {
      const figure = axis.closest("figure");
      const chart = figure?.querySelector("[id$='-title']")?.id ?? `axis ${n}`;
      const outer = [...document.querySelectorAll(".chart-plot")].find(
        (p) => p.contains(axis) && !p.parentElement?.closest(".chart-plot"),
      ) as HTMLElement | undefined;
      const plotEm = outer
        ? outer.getBoundingClientRect().width / Number.parseFloat(getComputedStyle(outer).fontSize)
        : 0;
      const box = axis.getBoundingClientRect();
      const next = axis.nextElementSibling ?? axis.parentElement?.nextElementSibling ?? null;
      const labels = [...axis.querySelectorAll<HTMLElement>(".chart-plot__x-label")];
      const visible = (el: HTMLElement) =>
        getComputedStyle(el).display !== "none" && el.getBoundingClientRect().width > 0;
      const shown = labels.filter(visible).map((el) => {
        const r = el.getBoundingClientRect();
        const range = document.createRange();
        range.selectNodeContents(el);
        const t = el.textContent?.trim() ?? "";
        return {
          t,
          left: r.left,
          right: r.right,
          top: r.top,
          bottom: r.bottom,
          anchor: box.left + (Number.parseFloat(el.style.left) / 100) * box.width,
          lines: new Set([...range.getClientRects()].map((c) => Math.round(c.top))).size,
          words: t.split(/\s+/).length,
        };
      });
      return {
        chart,
        display: getComputedStyle(axis).display,
        plotEm,
        top: box.top,
        bottom: box.bottom,
        left: box.left,
        right: box.right,
        nextTop: next ? next.getBoundingClientRect().top : null,
        all: labels.length,
        firstShown: labels[0] ? visible(labels[0]) : false,
        lastShown: labels.at(-1) ? visible(labels.at(-1) as HTMLElement) : false,
        shown,
      };
    }),
  );

const overlaps = (s: Shown[]): string[] => {
  const out: string[] = [];
  for (let i = 0; i < s.length; i++)
    for (let j = i + 1; j < s.length; j++) {
      const a = s[i] as Shown;
      const b = s[j] as Shown;
      const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
      const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (w > 0.5 && h > 0.5) out.push(`"${a.t}" overlaps "${b.t}"`);
    }
  return out;
};

test.describe("E8-1: FP-19, the step chart's two dates on a phone", () => {
  test("the last date shows on every plot of at least 22em; the gap below stays under 22em", async ({ page }) => {
    test.skip(width(page) !== 320, "sweeps its own widths from the 320 projects");
    test.setTimeout(180_000);
    const height = page.viewportSize()?.height ?? 900;
    await gotoPage(page, "/fixtures/components/StepLineChart/edge-cases/");
    const problems: string[] = [];
    for (const [text, from, to] of [
      [100, 300, 600],
      [200, 600, 700],
    ] as const) {
      await setTextSize(page, text);
      const gap: number[] = [];
      for (let w = from; w <= to; w += 2) {
        await page.setViewportSize({ width: w, height });
        await settle(page);
        const axis = (await measure(page)).find((a) => a.chart === "gaps-title");
        if (!axis) {
          problems.push(`${w}px ${text}%: no gaps-title axis`);
          continue;
        }
        if (!axis.firstShown) problems.push(`${w}px ${text}%: first date lost`);
        for (const o of overlaps(axis.shown)) problems.push(`${w}px ${text}%: ${o}`);
        if (!axis.lastShown) {
          gap.push(w);
          if (axis.plotEm >= 22) problems.push(`${w}px ${text}%: last date lost on a ${axis.plotEm.toFixed(2)}em plot`);
        }
      }
      test.info().annotations.push({
        type: `FP-19 accepted gap at ${text}% text (last date not shown)`,
        description: gap.length ? `${gap[0]}-${gap.at(-1)}px (${gap.length} widths)` : "none",
      });
      // The accepted gap: under 22em of plot, 306-328px at 100% text (600-640px at 200%). Never wider than that.
      if (text === 100 && gap.some((w) => w > 328)) problems.push(`100%: gap reaches ${Math.max(...gap)}px`);
    }
    expect(problems).toEqual([]);
  });
});

test.describe("E8-2: FP-20, a tight axis of just the first and last", () => {
  for (const p of ["Heatmap/default", "Heatmap/edge-cases", "SmallMultiples/default", "LineChart/edge-cases"]) {
    test(`${p}: whole words, no overlap, on its stops, inside the axis, clear of what follows`, async ({ page }) => {
      test.skip(![320, 360, 390].includes(width(page)), "320, 360 and 390");
      await gotoPage(page, `/fixtures/components/${p}/`);
      const problems: string[] = [];
      let tallest = 0;
      for (const text of [150, 200]) {
        await setTextSize(page, text);
        await settle(page);
        for (const a of await measure(page)) {
          if (a.display !== "flex") continue; // only the two-label tight axes
          const at = `${text}% ${a.chart}`;
          tallest = Math.max(tallest, a.bottom - a.top);
          for (const o of overlaps(a.shown)) problems.push(`${at}: ${o}`);
          if (a.shown.length !== 2) problems.push(`${at}: ${a.shown.length} labels shown, not first and last`);
          for (const s of a.shown) {
            if (s.lines > s.words) problems.push(`${at}: "${s.t}" breaks inside a word (${s.lines} lines)`);
            if (s.left < a.left - 1 || s.right > a.right + 1) problems.push(`${at}: "${s.t}" leaves its axis`);
            if (s.bottom > a.bottom + 1) problems.push(`${at}: "${s.t}" runs below its axis`);
            if (s.anchor < s.left - 1.5 || s.anchor > s.right + 1.5) problems.push(`${at}: "${s.t}" is off its stop`);
          }
          if (a.nextTop !== null && a.nextTop < a.bottom - 1) problems.push(`${at}: what follows overlaps the axis`);
        }
      }
      test.info().annotations.push({ type: "tallest two-label tight axis (px)", description: tallest.toFixed(0) });
      expect(problems).toEqual([]);
    });
  }
});

test.describe("E8-3: the last label takes its own row only when the two do not fit side by side", () => {
  test("policy-decision at 200% text: 2023 and 2026 share one row", async ({ page }) => {
    test.skip(![320, 360].includes(width(page)), "320 and 360");
    await gotoPage(page, "/fixtures/pages/policy-decision/");
    await setTextSize(page, 200);
    await settle(page);
    const axis = (await measure(page)).find((a) => a.shown.some((s) => s.t === "2023"));
    expect(axis?.display).toBe("flex");
    expect(axis?.shown.map((s) => s.t)).toEqual(["2023", "2026"]);
    expect(Math.abs((axis?.shown[0]?.top ?? 0) - (axis?.shown[1]?.top ?? 1))).toBeLessThan(1);
  });

  test("SmallMultiples at 100% text: fiscal 2020 and fiscal 2024 on two rows, the last ending at its stop", async ({
    page,
  }) => {
    test.skip(width(page) !== 360, "360");
    await gotoPage(page, "/fixtures/components/SmallMultiples/default/");
    for (const a of (await measure(page)).filter((x) => x.display === "flex")) {
      const [first, last] = a.shown;
      expect(a.shown.map((s) => s.t)).toEqual(["fiscal 2020", "fiscal 2024"]);
      expect(first?.lines).toBe(1);
      expect(last?.lines).toBe(1);
      expect(last?.top ?? 0).toBeGreaterThanOrEqual((first?.bottom ?? 0) - 1);
      expect(Math.abs((last?.right ?? 0) - (last?.anchor ?? 0))).toBeLessThan(1.5);
    }
  });
});
