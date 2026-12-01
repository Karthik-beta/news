// Builder's sanity checks for the chart geometry (the formal tests are the component tester's): round-number
// axes with 4 to 6 gridlines that include zero for bars, bare labels written from exact decimals, and x labels
// thinned rather than rotated.
import { describe, expect, it } from "vitest";
import {
  axisWidth,
  bareNumber,
  displayExponent,
  largestMagnitude,
  niceScale,
  seriesSubtitle,
  tightLabels,
  withScale,
  xLabelPlan,
} from "./scale";

const usdMillions = { unit: "USD", currency: "USD", scale: "millions" as const };
const percent = { unit: "Percent", currency: null, scale: null };

describe("niceScale", () => {
  const ranges: [string, number[]][] = [
    ["Apple sales, US$ m", [274515, 365817, 394328, 383285, 391035]],
    ["inflation, %", [3.1, 3.2, 3.5, 2.4, 2.9]],
    ["all negative", [-5.7, -3.2, -1.1, -0.4]],
    ["mixed sign", [-3132.5, 1695.2, -984.4]],
    ["very small", [0.000000012, 0.000000018, 0.000000009]],
    ["very large", [1.2e17, 1.5e17]],
    ["one value", [42.5]],
    ["all zero", [0, 0, 0]],
  ];

  it.each(ranges)("%s: 3 to 6 round gridlines that contain the data and zero", (_name, values) => {
    const s = niceScale(values, percent);
    expect(s.ticks.length).toBeGreaterThanOrEqual(3);
    expect(s.ticks.length).toBeLessThanOrEqual(6);
    expect(s.min).toBeLessThanOrEqual(Math.min(0, ...values));
    expect(s.max).toBeGreaterThanOrEqual(Math.max(0, ...values));
    // Exactly one baseline, at zero.
    const base = s.ticks.filter((t) => t.baseline);
    expect(base).toHaveLength(1);
    expect(Number(base[0]?.value)).toBe(0);
    // Ticks are exact decimals of 1, 2 or 5 × 10^n steps: no float noise in any label.
    for (const t of s.ticks) {
      expect(t.value).toMatch(/^-?\d+(\.\d+)?$/);
      expect(t.label).not.toMatch(/\d[eE][+-]?\d/);
      expect(Number(t.label.replaceAll(",", "").replace("−", "-").replace("%", ""))).toBe(Number(t.value));
    }
    // Positions run from the top (max) to the bottom (min).
    expect(s.y(s.max)).toBeCloseTo(0);
    expect(s.y(s.min)).toBeCloseTo(100);
  });

  it("starts near the data when zero is not wanted, with the bottom line as the baseline", () => {
    const s = niceScale([2.4, 3.5], percent, { includeZero: false });
    expect(s.min).toBeGreaterThan(0);
    expect(s.ticks[0]?.baseline).toBe(true);
    expect(s.ticks.slice(1).some((t) => t.baseline)).toBe(false);
  });

  it("labels a money axis as bare numbers in the display unit, and puts % on the top percentage tick only", () => {
    const money = niceScale([274515, 391035], usdMillions, { displayExponent: 9 });
    expect(money.ticks.map((t) => t.label)).toEqual(["0", "100", "200", "300", "400"]);
    const pct = niceScale([3.1, 3.5], percent);
    const labels = pct.ticks.map((t) => t.label);
    expect(labels.at(-1)).toMatch(/%$/);
    expect(labels.slice(0, -1).every((l) => !l.endsWith("%"))).toBe(true);
  });

  it("writes negative ticks with a true minus", () => {
    const s = niceScale([-5.7, -0.4], percent);
    expect(s.ticks.some((t) => t.label.startsWith("−"))).toBe(true);
    expect(s.ticks.some((t) => t.label.startsWith("-"))).toBe(false);
  });
});

describe("bare numbers for value labels", () => {
  it("writes money in the compact unit with one decimal, never converting", () => {
    expect(displayExponent(["274515", "391035"], usdMillions)).toBe(9);
    expect(bareNumber("391035", usdMillions, 9)).toBe("391.0");
    expect(bareNumber("53768", usdMillions, 9)).toBe("53.8");
  });

  it("keeps percentages as published, one decimal at most", () => {
    expect(displayExponent(["2.4"], percent)).toBe(0);
    expect(bareNumber("2.4", percent, 0)).toBe("2.4");
    expect(bareNumber("66.0", percent, 0)).toBe("66.0");
    expect(bareNumber("-5.7", percent, 0)).toBe("−5.7");
    expect(bareNumber("0", percent, 0)).toBe("0");
  });

  it("finds the value with the largest magnitude as written", () => {
    expect(largestMagnitude(["-3132.5", "1695.2"])).toBe("-3132.5");
    expect(largestMagnitude([])).toBeNull();
  });
});

describe("x labels", () => {
  it("always labels the first and last period and thins the rest on phones", () => {
    const labels = Array.from({ length: 60 }, (_, i) => `M${i}`);
    const xs = labels.map((_, i) => (i / 59) * 100);
    const plan = xLabelPlan(labels, xs);
    expect(plan[0]?.phone && plan[0]?.wide).toBe(true);
    expect(plan[59]?.phone && plan[59]?.wide).toBe(true);
    const phone = plan.filter((p) => p.phone).length;
    const wide = plan.filter((p) => p.wide).length;
    expect(phone).toBeLessThanOrEqual(wide);
    expect(phone).toBeLessThanOrEqual(10);
  });

  it("labels every period when they fit", () => {
    const plan = xLabelPlan(["2020", "2021", "2022", "2023", "2024"], [0, 25, 50, 75, 100]);
    expect(plan.every((p) => p.wide && p.phone)).toBe(true);
  });

  it("keeps fewer labels for a tight plot (large text on a phone), each with room that never meets a neighbour's", () => {
    const labels = ["fiscal 2020", "fiscal 2021", "fiscal 2022", "fiscal 2023", "fiscal 2024"];
    const xs = [10, 30, 50, 70, 90];
    const plan = xLabelPlan(labels, xs);
    const tight = plan.filter((p) => p.tight);
    expect(tight.map((p) => p.label)).toEqual(["fiscal 2020", "fiscal 2024"]);
    // First and last are pinned and run towards each other: each may take at most half the gap between them.
    for (const p of tight) expect(p.room).toBeLessThanOrEqual((90 - 10) / 2);
    expect(plan.filter((p) => !p.tight).every((p) => p.room === 0)).toBe(true);
  });

  it("gives a tight middle label the smaller gap to a neighbour, centred on its stop", () => {
    const labels = Array.from({ length: 13 }, (_, i) => `M${i}`);
    const xs = labels.map((_, i) => (i / 12) * 100);
    const rooms = tightLabels(labels, xs);
    const shown = [...rooms.keys()].sort((a, b) => a - b);
    expect(shown[0]).toBe(0);
    expect(shown[shown.length - 1]).toBe(12);
    expect(shown.length).toBeGreaterThan(2);
    const mid = shown[1] as number;
    const gap = Math.min(
      (xs[mid] as number) - (xs[shown[0] as number] as number),
      (xs[shown[2] as number] as number) - (xs[mid] as number),
    );
    expect(rooms.get(mid)).toBeLessThanOrEqual(gap);
  });

  it("measures the axis labels in ch", () => {
    expect(axisWidth([{ label: "400" }, { label: "−1,000" }])).toBe("6ch");
  });
});

describe("withScale", () => {
  it("names the scale bare labels drop, and nothing when there is none (FP-4)", () => {
    expect(withScale("GDP, current US$, 2021 to 2025", 12)).toBe("GDP, current US$, 2021 to 2025, trillions");
    expect(withScale("Net sales, US$", 9)).toBe("Net sales, US$, billions");
    expect(withScale("Unemployment rate, %", 0)).toBe("Unemployment rate, %");
  });
  it("leaves a subtitle that already names the scale as written", () => {
    expect(withScale("Net sales, US$ bn", 9)).toBe("Net sales, US$ bn");
    expect(withScale("GDP, trillions of US$", 12)).toBe("GDP, trillions of US$");
    expect(withScale("Payrolls, thousands", 3)).toBe("Payrolls, thousands");
  });
  it("replaces another scale's word with the one the labels are shown in, in the same form", () => {
    // The labels are rescaled to trn, so a subtitle saying "bn" or "m" would disagree with them.
    expect(withScale("Net sales, US$ bn", 12)).toBe("Net sales, US$ trn");
    expect(withScale("Synthetic amounts, 2024, US$ m", 12)).toBe("Synthetic amounts, 2024, US$ trn");
    expect(withScale("GDP, current US$ trillions", 6)).toBe("GDP, current US$ millions");
    expect(withScale("Millions of US$, 2024", 9)).toBe("Billions of US$, 2024");
    expect(withScale("Payrolls, thousand jobs", 6)).toBe("Payrolls, million jobs");
    // A bare abbreviation with no currency may be a unit ("m" for metres): left alone, the scale appended.
    expect(withScale("Payrolls, k", 6)).toBe("Payrolls, k, millions");
    expect(withScale("Payrolls, k", 3)).toBe("Payrolls, k");
    expect(withScale("Net sales, US$ bn", 3)).toBe("Net sales, US$ thousands");
    // Only whole scale words: "bank" and "km" are left alone.
    expect(withScale("Bank lending, km of road", 9)).toBe("Bank lending, km of road, billions");
    // Exponent 0 (percentages, values under a thousand) is never touched.
    expect(withScale("Net sales, US$ bn", 0)).toBe("Net sales, US$ bn");
  });
});

describe("seriesSubtitle", () => {
  const usd = (scale: "millions" | null, ...values: (string | null)[]) => ({
    unit: "USD",
    currency: "USD",
    scale,
    points: values.map((value) => ({ value })),
  });
  it("uses every series' values in the first series' measure", () => {
    expect(seriesSubtitle("Net sales, US$", [usd("millions", "274515", null), usd("millions", "391035")])).toBe(
      "Net sales, US$, billions",
    );
  });
  it("adds nothing for percentages, values written in full, or no series", () => {
    expect(seriesSubtitle("Rate, %", [{ unit: "%", currency: null, scale: null, points: [{ value: "4.5" }] }])).toBe(
      "Rate, %",
    );
    expect(seriesSubtitle("Price, US$", [usd(null, "212.5")])).toBe("Price, US$");
    expect(seriesSubtitle("Empty", [])).toBe("Empty");
  });
});
