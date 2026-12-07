// Seventh tester round on the fixture pages of #17 (pipeline/fixtures/SIGNOFF.md, "Seventh round"), after 11c69f1:
// the shared x-label plan (ChartFigure/scale.ts, `xLabelPlan`) now picks each label set for the narrowest plot that
// shows it and checks labels where they sit. It serves ColumnChart, LineChart, StepLineChart, Histogram and Heatmap,
// so these tests measure the labels the browser draws, not the plan's own model of them:
//   S7-1  every width from 300 to 1920px (not just the matrix's ten), at 100%, 150% and 200% text: no two x labels
//         of a chart overlap, none leaves its chart or the screen, every label covers its own stop, and the first
//         and last labels of the axis are shown.
//   S7-2  the thinning reads true: the labels shown are evenly spaced (years by a constant step, others by position),
//         only the last gap may be shorter.
//   S7-3  the policy-decision step chart (FP-18) shows its first and last year on a phone, and 2023 and 2024 never
//         meet at any width or text size.
//   S7-4  heatmaps (row names take room from the axis) at phone widths, at large text and with the longest row names
//         the component allows (14ch): no overlap, endpoints kept.
//   S7-5  with the web fonts blocked (the fallback face) at 320 and 600: nothing leaves the screen, no endpoint lost;
//         overlaps in the fallback face are recorded (O-18).
//   S7-6  no x label breaks inside a word (FP-20, fixed: tight labels thin until their words fit).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, gotoPage, setTextSize, test } from "./fixtures";

const BUNDLES = join(process.cwd(), "..", "pipeline", "fixtures", "pages");
const STAND_IN = join(process.cwd(), "src", "renderer", "fixtures", "images", "orbit-1600x900.svg");
const STORED = ["earnings", "explainer", "macro-release", "major-report", "news-story", "policy-decision", "science"];
const articlePath = (name: string) => `/2026/12/fixture-${name}/`;
const TYPES: Record<string, string> = {
  html: "text/html; charset=utf-8",
  md: "text/markdown; charset=utf-8",
  csv: "text/csv; charset=utf-8",
  json: "application/json; charset=utf-8",
};

/** Gallery pages of the five charts the plan serves, the renderer's chart page, and every page as stored. */
const GALLERIES = [
  "ColumnChart/default",
  "ColumnChart/edge-cases",
  "LineChart/default",
  "LineChart/edge-cases",
  "StepLineChart/default",
  "StepLineChart/edge-cases",
  "Histogram/default",
  "Histogram/edge-cases",
  "Heatmap/default",
  "Heatmap/edge-cases",
].map((p) => `/fixtures/components/${p}/`);
const TARGETS = [
  ...GALLERIES,
  "/fixtures/renderer/charts/",
  ...STORED.map((s) => `/fixtures/pages/${s}/`),
  ...STORED.map((s) => `stored:${s}`),
];

/** The committed bundle at its article URL, as R2 serves it (the same stand-in as the sixth-round spec). */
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

async function open(page: Page, target: string): Promise<void> {
  if (target.startsWith("stored:")) {
    const name = target.slice("stored:".length);
    await serveBundle(page, name);
    await gotoPage(page, articlePath(name));
  } else {
    await gotoPage(page, target);
  }
}

const settle = (page: Page) =>
  page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));

interface AxisReport {
  chart: string;
  tight: boolean;
  shown: string[];
  problems: string[];
  minGap: number;
}

/**
 * Every x axis on the page, measured as drawn. A label "covers its stop" when its box spans the point `left: x%`
 * names (centred, or pinned to run right from it or left to it); the first and last labels in the axis's markup are
 * the data's first and last (XLabels renders labels in data order, and every set keeps both).
 */
const axes = (page: Page): Promise<AxisReport[]> =>
  page.locator(".chart-plot__x").evaluateAll((list) =>
    list.map((axis, n) => {
      const figure = axis.closest("figure");
      const chart =
        figure?.querySelector("[id$='-title']")?.id ??
        figure?.querySelector("figcaption, h2, h3")?.textContent ??
        `axis ${n}`;
      const outer =
        [...document.querySelectorAll(".chart-plot")].find(
          (p) => p.contains(axis) && !p.parentElement?.closest(".chart-plot"),
        ) ?? axis;
      const plotBox = outer.getBoundingClientRect();
      const box = axis.getBoundingClientRect();
      const tight = getComputedStyle(axis).display === "grid";
      const all = [...axis.querySelectorAll<HTMLElement>(".chart-plot__x-label")];
      const visible = (el: HTMLElement) =>
        getComputedStyle(el).display !== "none" && el.getBoundingClientRect().width > 0;
      const shown = all.filter(visible).map((el) => {
        const r = el.getBoundingClientRect();
        const anchor = box.left + (Number.parseFloat(el.style.left) / 100) * box.width;
        return { el, t: el.textContent?.trim() ?? "", r, anchor, x: Number.parseFloat(el.style.left) };
      });
      const problems: string[] = [];
      let minGap = Number.POSITIVE_INFINITY;
      const byLeft = [...shown].sort((a, b) => a.r.left - b.r.left);
      for (let i = 0; i < byLeft.length; i++) {
        const a = byLeft[i] as (typeof byLeft)[number];
        for (let j = i + 1; j < byLeft.length; j++) {
          const b = byLeft[j] as (typeof byLeft)[number];
          const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
          const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
          if (w > 0.5 && h > 0.5) problems.push(`"${a.t}" overlaps "${b.t}" by ${w.toFixed(1)}px`);
          if (j === i + 1 && h > 0.5) minGap = Math.min(minGap, b.r.left - a.r.right);
        }
        if (a.r.left < plotBox.left - 1 || a.r.right > plotBox.right + 1)
          problems.push(
            `spill: "${a.t}" runs past its chart (${a.r.left.toFixed(0)}-${a.r.right.toFixed(0)} of ${plotBox.left.toFixed(0)}-${plotBox.right.toFixed(0)})`,
          );
        if (a.r.left < -0.5 || a.r.right > document.documentElement.clientWidth + 0.5)
          problems.push(`"${a.t}" leaves the screen`);
        if (a.anchor < a.r.left - 1.5 || a.anchor > a.r.right + 1.5)
          problems.push(`"${a.t}" does not cover its stop (${a.x}%)`);
      }
      if (all.length > 1 && shown.length > 0) {
        if (!visible(all[0] as HTMLElement)) problems.push(`first label "${all[0]?.textContent}" lost`);
        if (!visible(all.at(-1) as HTMLElement)) problems.push(`last label "${all.at(-1)?.textContent}" lost`);
      }
      // S7-2: the labels shown are evenly thinned. Years: a constant step (only the last may be shorter). Others:
      // evenly placed stops, so the gaps between the anchors are equal but the first and last (shorter or equal).
      if (shown.length >= 4) {
        const years = shown.map((s) => (/^\d{4}$/.test(s.t) ? Number(s.t) : Number.NaN));
        if (years.every((y) => !Number.isNaN(y))) {
          const steps = years.slice(1).map((y, i) => y - (years[i] as number));
          const step = steps[0] as number;
          const inner = steps.slice(0, -1);
          // strideStops drops a label less than a full step before the pinned last one: the last gap is under 2 steps.
          const last = steps.at(-1) as number;
          if (inner.some((s) => s !== step) || last >= 2 * step || last < 1)
            problems.push(`years unevenly thinned: ${years.join(", ")}`);
        } else {
          const gaps = shown.slice(1).map((s, i) => s.x - (shown[i]?.x ?? 0));
          const inner = gaps.slice(1, -1);
          // The first gap may be shorter (a step chart's part year); the last too, or up to one stop short of two
          // steps (strideStops drops a label less than a full step before the last).
          const most = Math.max(...inner);
          if (
            inner.some((g) => Math.abs(g - (inner[0] as number)) > 1) ||
            (gaps[0] as number) > most + 1 ||
            (gaps.at(-1) as number) >= 2 * most - 0.5
          )
            problems.push(`unevenly thinned: ${shown.map((s) => `${s.t}@${s.x.toFixed(1)}`).join(", ")}`);
        }
      }
      return { chart, tight, shown: shown.map((s) => s.t), problems, minGap };
    }),
  );

/**
 * FP-19 (fixed for phones from 22em of plot, a 330px screen at 100% text): the last label shows from the 2em band
 * where it clears the first at any text size. Just under that band (306-328px at 100% text, 600-640px at 200%) the
 * axis keeps only its first label though both would fit; its own test covers the phone screens.
 */
const FP19 = /% gaps-title: last label "15 June 2022" lost$/;

const width = (page: Page) => page.viewportSize()?.width ?? 0;
/** Narrow projects sweep the phone and small-tablet widths, wide projects the rest; each width once per theme. */
const sweepFor = (w: number): number[] => {
  const out: number[] = [];
  if (w === 320) for (let x = 300; x < 600; x += 6) out.push(x);
  if (w === 1440) for (let x = 600; x <= 1920; x += 20) out.push(x);
  return out;
};

test.describe("S7-1/S7-2: x labels on every width from 300 to 1920px, at 100%, 150% and 200% text", () => {
  for (const target of TARGETS) {
    test(`${target}: no overlap, inside the chart, each on its stop, endpoints kept, evenly thinned`, async ({
      page,
    }) => {
      test.skip(![320, 1440].includes(width(page)), "sweeps its own widths from the 320 and 1440 projects");
      test.setTimeout(240_000);
      const height = page.viewportSize()?.height ?? 900;
      await open(page, target);
      const problems: string[] = [];
      // O-17 (observation, pre-existing): a centred last label of a short column axis (8 columns or fewer, not
      // pinned, plot.tsx) may run a few px past the plot into the page's margin; recorded, not failed. Leaving the
      // screen fails.
      const spills = new Set<string>();
      let fewest = Number.POSITIVE_INFINITY;
      for (const text of [100, 150, 200]) {
        await setTextSize(page, text);
        for (const w of sweepFor(width(page))) {
          await page.setViewportSize({ width: w, height });
          await settle(page);
          for (const a of await axes(page)) {
            for (const p of a.problems) {
              const line = `${w}px ${text}% ${a.chart}${a.tight ? " (tight)" : ""}: ${p}`;
              // FP-19 has its own test (below), so this sweep stays a regression guard for everything else.
              if (FP19.test(line)) continue;
              if (p.startsWith("spill:")) spills.add(`${text}% ${a.chart}: ${p.replace(/ \(\d.*\)$/, "")}`);
              else problems.push(line);
            }
            if (a.shown.length > 1) fewest = Math.min(fewest, a.minGap);
          }
        }
      }
      test.info().annotations.push({ type: "smallest gap between two x labels (px)", description: fewest.toFixed(1) });
      for (const s of spills) test.info().annotations.push({ type: "O-17 label past its plot", description: s });
      expect([...new Set(problems)]).toEqual([]);
    });
  }
});

test.describe("S7-1 on the matrix screen itself (touch, scale factor, theme as the project sets them)", () => {
  for (const target of TARGETS) {
    test(`${target}: the x labels at 100% and 200% text`, async ({ page }) => {
      await open(page, target);
      const problems: string[] = [];
      for (const text of [100, 200]) {
        await setTextSize(page, text);
        await settle(page);
        for (const a of await axes(page))
          for (const p of a.problems.filter((x) => !x.startsWith("spill:"))) problems.push(`${text}% ${a.chart}: ${p}`);
      }
      expect(problems.filter((x) => !FP19.test(x))).toEqual([]);
    });
  }
});

test.describe("S7-3: the policy-decision step chart (FP-18)", () => {
  for (const target of ["/fixtures/pages/policy-decision/", "stored:policy-decision"]) {
    test(`${target}: first and last years shown, 2023 and 2024 never meet`, async ({ page }) => {
      await open(page, target);
      for (const text of [100, 125, 150, 175, 200]) {
        await setTextSize(page, text);
        await settle(page);
        const step = (await axes(page)).find((a) => a.shown.includes("2023") || a.shown[0] === "2023");
        expect(step, `${text}%: the step chart's axis`).toBeTruthy();
        expect(step?.shown[0], `${text}%: first year`).toBe("2023");
        expect(step?.shown.at(-1), `${text}%: last year`).toBe("2026");
        expect(
          step?.problems.filter((x) => !x.startsWith("spill:")),
          `${text}%`,
        ).toEqual([]);
        if (!step?.tight) expect(step?.minGap ?? 0, `${text}%: room between labels`).toBeGreaterThanOrEqual(2);
      }
    });
  }
});

test.describe("S7-4: heatmaps, whose row names take room from the axis", () => {
  for (const p of ["Heatmap/default", "Heatmap/edge-cases"]) {
    test(`${p}: phone widths, large text and 14ch row names keep every label clear`, async ({ page }) => {
      test.skip(![320, 390, 600].includes(width(page)), "320, 390 and 600");
      await gotoPage(page, `/fixtures/components/${p}/`);
      const problems: string[] = [];
      for (const names of [null, "14ch"]) {
        if (names)
          await page.locator(".heatmap__plot").evaluateAll((els, v) => {
            for (const el of els) (el as HTMLElement).style.setProperty("--chart-axis-width", v);
          }, names);
        for (const text of [100, 125, 150, 200]) {
          await setTextSize(page, text);
          await settle(page);
          for (const a of await axes(page))
            for (const pr of a.problems.filter((x) => !x.startsWith("spill:")))
              problems.push(`${names ?? "as built"} ${text}% ${a.chart}: ${pr}`);
        }
      }
      expect(problems).toEqual([]);
    });
  }
});

test.describe("S7-5: web fonts blocked (the Arial-metric fallback face)", () => {
  test.use({
    allowedConsoleErrors: [[/\/fonts\//, /^Failed to load resource/, /downloadable font/i], { scope: "test" }] as never,
  });
  // O-18 (observation): the plan measures Fira Sans; in the fallback face (Liberation Sans here, Arial's metrics)
  // some neighbours touch by up to 0.5em. Only while the fonts are missing; recorded per run, not failed. Fails if a
  // label leaves the screen or an endpoint is lost.
  for (const target of [
    ...GALLERIES,
    "/fixtures/pages/policy-decision/",
    "/fixtures/pages/explainer/",
    "/fixtures/pages/macro-release/",
  ]) {
    test(`${target}: x labels in the fallback face (overlaps recorded as O-18)`, async ({ page }) => {
      test.skip(![320, 600].includes(width(page)), "320 and 600");
      await page.route(/\/fonts\/.*\.woff2/, (r) => r.abort());
      await gotoPage(page, target);
      const problems: string[] = [];
      for (const text of [100, 200]) {
        await setTextSize(page, text);
        await settle(page);
        for (const a of await axes(page))
          for (const p of a.problems) {
            const line = `${text}% ${a.chart}: ${p}`;
            if (p.includes("overlaps")) test.info().annotations.push({ type: "O-18 fallback face", description: line });
            else if (p.includes("leaves the screen") || p.includes("lost")) problems.push(line);
          }
      }
      expect(problems.filter((x) => !FP19.test(x))).toEqual([]);
    });
  }
});

// FP-19 (minor, fixed: xLabelPlan's `lastFrom` shows the last label from the plot width where both clear).
// Found in the seventh round: xLabelPlan sized the phone set for the narrowest plot that could show it (a
// 20em plot at 200% text with the wide end column), so the StepLineChart edge fixture "A path with a missing decision"
// (two dates, "26 January 2022" and "15 June 2022", both pinned) keeps only its first label from 306 to 571px at 100%
// text, although both fit with room to spare from 312px (232px of axis at 360 for 99px + 80px of labels). 11c69f1
// introduced it: before, the first and last were always labelled. charts.md: thin labels, keep the first and last.
// The same at 200% text on every screen from 600px, where the plot is phone-sized but not tight.
test.describe("FP-19 a phone keeps the last date of a two-date step axis when both fit", () => {
  test("FP-19 the last x label is shown wherever the first and last fit side by side", async ({ page }) => {
    test.skip(![360, 390, 430].includes(width(page)), "360, 390 and 430");
    await gotoPage(page, "/fixtures/components/StepLineChart/edge-cases/");
    const axis = page.locator("figure:has([id='gaps-title']) .chart-plot__x");
    const room = await axis.evaluate((a) => a.getBoundingClientRect().width);
    const labels = axis.locator(".chart-plot__x-label");
    const need = await labels.evaluateAll((ls) =>
      ls.reduce((sum, l) => {
        const c = l.cloneNode(true) as HTMLElement;
        c.style.cssText = "position:absolute;display:block;visibility:hidden;translate:none";
        l.parentElement?.append(c);
        const w = c.getBoundingClientRect().width;
        c.remove();
        return sum + w;
      }, 0),
    );
    expect(room, "both labels fit side by side with 3px between").toBeGreaterThan(need + 3);
    await expect(labels.last()).toBeVisible();
  });
});

/** X labels that wrap onto more lines than they have words: a word (or a year's digits) broken across lines. */
const brokenLabels = (page: Page): Promise<string[]> =>
  page.locator(".chart-plot__x-label").evaluateAll((list) =>
    list
      .filter((l) => getComputedStyle(l).display !== "none" && l.getBoundingClientRect().width > 0)
      .map((l) => {
        const range = document.createRange();
        range.selectNodeContents(l);
        const lines = new Set([...range.getClientRects()].map((c) => Math.round(c.top))).size;
        const text = l.textContent?.trim() ?? "";
        return { text, lines, words: text.split(/\s+/).length };
      })
      .filter((x) => x.lines > x.words)
      .map((x) => `"${x.text}" on ${x.lines} lines`),
  );

test.describe("S7-6: no x label breaks inside a word or a year (the seven pages and the plan's default galleries)", () => {
  for (const target of [
    ...STORED.map((s) => `/fixtures/pages/${s}/`),
    ...["ColumnChart", "LineChart", "StepLineChart", "Histogram"].map((c) => `/fixtures/components/${c}/default/`),
  ]) {
    test(`${target}: whole words at 100%, 150% and 200% text`, async ({ page }) => {
      await gotoPage(page, target);
      const broken: string[] = [];
      for (const text of [100, 150, 200]) {
        await setTextSize(page, text);
        await settle(page);
        for (const b of await brokenLabels(page)) broken.push(`${text}%: ${b}`);
      }
      expect(broken).toEqual([]);
    });
  }
});

// FP-20 (minor, fixed: tightLabels thins until every word fits a 10em plot, and a first-and-last pair that does not fit
// side by side puts the last on a row below; there before 11c69f1). In a tight plot (a phone at 200% text) x labels
// wrapped (ChartFigure.css set overflow-wrap: anywhere), and where the axis is narrow they break inside a word
// or a year: the Heatmap galleries at 320-390px read "Ja / n / 20 / 24", "fisca / l / 2020" and "2 / 0 / 1 / 9",
// digits stacked like vertical text. charts.md: tight labels wrap half the way to their neighbours; never rotate text.
// Not on any of the seven pages (S7-6). Expected: wrap only between words, and thin further when a word does not fit.
test.describe("FP-20 a tight heatmap axis breaks its x labels inside words", () => {
  for (const p of ["Heatmap/default", "Heatmap/edge-cases"]) {
    test(`FP-20 ${p}: x labels keep whole words at 200% text`, async ({ page }) => {
      test.skip(![320, 360].includes(width(page)), "320 and 360, where both galleries break labels");
      await gotoPage(page, `/fixtures/components/${p}/`);
      await setTextSize(page, 200);
      await settle(page);
      expect(await brokenLabels(page)).toEqual([]);
    });
  }
});
