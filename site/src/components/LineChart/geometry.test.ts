// Builder's sanity checks for line and step-line geometry: positions by date, end labels kept apart, the path
// broken at gaps and held flat between decisions.
import { describe, expect, it } from "vitest";
import { placeNoteNumbers, spreadLabels, stopPositions } from "./geometry";
import { linePath } from "./LineChartPlot.client";

describe("stopPositions", () => {
  const slot = (date: string | null, i: number) => ({ ref: `pd_${i}`, label: `P${i}`, date });

  it("spaces periods evenly, or by date for step lines when every period has one", () => {
    const dated = [slot("2022-01-26", 0), slot("2022-03-16", 1), slot("2024-12-18", 2)];
    expect(stopPositions(dated, false)).toEqual([0, 50, 100]);
    const byDate = stopPositions(dated, true);
    expect(byDate[0]).toBe(0);
    expect(byDate[2]).toBe(100);
    expect(byDate[1]).toBeLessThan(10);
  });

  it("falls back to even spacing when a period has no date, and centres a single period", () => {
    expect(stopPositions([slot("2022-01-01", 0), slot(null, 1)], true)).toEqual([0, 100]);
    expect(stopPositions([slot(null, 0)], true)).toEqual([50]);
  });
});

describe("spreadLabels", () => {
  it("keeps labels at least a gap apart and inside the plot, in their order", () => {
    const out = spreadLabels([50, 52, 51, 99], 10);
    const sorted = [...out].sort((a, b) => a - b);
    for (let i = 1; i < sorted.length; i++) {
      expect((sorted[i] as number) - (sorted[i - 1] as number)).toBeGreaterThanOrEqual(10 - 1e-9);
    }
    expect(Math.max(...out)).toBeLessThanOrEqual(100);
    expect(out[0]).toBeLessThan(out[2] as number); // 50 stays above 51
  });

  it("leaves labels that do not collide where they are", () => {
    expect(spreadLabels([10, 60], 10)).toEqual([10, 60]);
  });
});

describe("linePath", () => {
  it("breaks the line at gaps", () => {
    expect(linePath([0, 50, 100], [10, null, 30], "linear")).toBe("M0.0,100.0M1000.0,300.0");
  });

  it("holds each value flat until the next stop for step lines", () => {
    expect(linePath([0, 50, 100], [80, 60, 60], "step")).toBe("M0.0,800.0H500.0V600.0H1000.0V600.0");
  });
});

describe("placeNoteNumbers", () => {
  // Each label's span in % of the plot, as placeNoteNumbers judges it.
  const spans = (xs: number[], px: number) =>
    placeNoteNumbers(xs, px).flatMap((p, i) => {
      if (p.label === null) return [];
      const x = xs[i] as number;
      const w = ((p.label.length * 7.5 + 8) / px) * 100;
      return [{ row: p.row, from: x > 70 ? x - w : x, to: x > 70 ? x : x + w }];
    });

  it("joins a number with no room on either row to the label before it (LC-1)", () => {
    // Three neighbouring months of a 60-month series.
    expect(placeNoteNumbers([0, 1.7, 3.4], 230)).toEqual([
      { label: "1", row: 0 },
      { label: "2, 3", row: 1 },
      { label: null, row: 1 },
    ]);
    expect(placeNoteNumbers([96, 98, 100], 230).map((p) => p.label)).toEqual(["1", "2, 3", null]);
  });

  it("never puts two labels on one row where they would touch, on the plot or above a tight plot", () => {
    const cases = [[0, 1.7, 3.4], [0, 10, 20], [40, 45, 50], [69, 71, 73], [0, 50, 100], [10, 30], [50]];
    for (const xs of cases) {
      for (const px of [230, 100]) {
        const s = spans(xs, px);
        for (const a of s)
          for (const b of s)
            if (a !== b && a.row === b.row) expect(a.to < b.from || b.to < a.from, `${xs} ${px}`).toBe(true);
        // Every number is shown once.
        const shown = placeNoteNumbers(xs, px).flatMap((p) => (p.label ? p.label.split(", ") : []));
        expect(shown).toEqual(xs.map((_, i) => String(i + 1)));
      }
    }
  });

  it("leaves notes far apart each with its own number", () => {
    expect(placeNoteNumbers([0, 50, 100], 230).map((p) => p.label)).toEqual(["1", "2", "3"]);
  });
});
