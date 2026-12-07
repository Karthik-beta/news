// Component tester's checks for PR #131 (news-component-testing, scoped to what changed): a key figure whose value is
// a dv_ change shows a signed figure (KeyFigure/change.ts `figureText`, SourceRef `shown`), and `withScale` replaces
// a subtitle's scale word that disagrees with the bare labels (ChartFigure/scale.ts). Areas: Data, Formatting,
// Content edge cases, Server rendering (HTML = Markdown), Design-system compliance, Accessibility (names).
// The findings (WS-1 to WS-3, KF-1) were `it.fails` until the fix round made them plain passing tests.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { JSDOM } from "jsdom";
import { describe, expect, it } from "vitest";
import { withScale } from "../../src/components/ChartFigure/scale";
import { figureText } from "../../src/components/KeyFigure/change";
import { formatValue, type ResolvedValue } from "../../src/renderer/data/resolve";
import { componentFixtureBundle, componentFixtures } from "../../src/renderer/fixtures/component-pages";
import { fixtureLibrary } from "../../src/renderer/fixtures/library";
import { renderPage } from "../../src/renderer/render";
import { repoRoot } from "../support/tokens";

const MINUS = "−";
type OkValue = Extract<ResolvedValue, { ok: true }>;
type Formula = "pct_change" | "pp_change" | "diff" | "share";

/** A resolved value as the resolver builds it; dv_ when a formula is given. */
function value(v: string, opts: Partial<OkValue> & { formula?: Formula } = {}): OkValue {
  const { formula, ...rest } = opts;
  return {
    ok: true,
    ref: formula ? "dv_test" : "dp_test",
    kind: formula ? "dv" : "dp",
    label: "Test",
    value: v,
    valueText: formula ? null : v,
    unit: "%",
    currency: null,
    scale: null,
    sourceDecimals: 1,
    period: null,
    sources: [],
    derived: formula ? { formula, inputs: ["dp_a", "dp_b"] } : null,
    locator: null,
    ...rest,
  };
}

describe("figureText: a dv_ change is a signed figure, its sign from the value (content-style.md, Change words)", () => {
  it.each<[string, OkValue, string]>([
    ["pct_change up", value("0.1", { formula: "pct_change" }), "+0.1%"],
    ["pct_change down", value("-0.3", { formula: "pct_change" }), `${MINUS}0.3%`],
    ["pp_change down, in points", value("-0.3", { formula: "pp_change", unit: "pp" }), `${MINUS}0.3 points`],
    [
      "pp_change of one point is singular",
      value("1", { formula: "pp_change", unit: "pp", sourceDecimals: 0 }),
      "+1 point",
    ],
    ["bp change", value("-25", { formula: "pp_change", unit: "bp", sourceDecimals: 0 }), `${MINUS}25 basis points`],
    [
      "diff of money up",
      value("5600", { formula: "diff", unit: "USD", currency: "USD", scale: "millions" }),
      "+$5.6bn",
    ],
    [
      "diff of money down",
      value("-210352", { formula: "diff", unit: "USD", currency: "USD", scale: "millions" }),
      `${MINUS}$210.4bn`,
    ],
    [
      "diff of a very large amount (≥ 1e12)",
      value("1250000", { formula: "diff", unit: "USD", currency: "USD", scale: "millions" }),
      "+$1.3trn",
    ],
    [
      "diff of a very small percentage keeps its digits",
      value("-0.0004", { formula: "pct_change", sourceDecimals: 4 }),
      `${MINUS}0.0004%`,
    ],
    [
      "diff of a count",
      value("-12000", { formula: "diff", unit: "jobs", scale: "thousands", sourceDecimals: 0 }),
      `${MINUS}12.0m`,
    ],
    ["diff in euros", value("1.2", { formula: "diff", unit: "EUR", currency: "EUR", scale: "billions" }), "+€1.2bn"],
    [
      "diff in rupees",
      value("-2100000", { formula: "diff", unit: "INR", currency: "INR", scale: "millions" }),
      `${MINUS}₹2.1trn`,
    ],
  ])("%s", (_name, v, expected) => {
    expect(figureText(v)).toBe(expected);
  });

  it("zero has no sign: neither '+0' nor '−0' (a signed zero would claim a direction)", () => {
    for (const z of ["0", "0.0", "-0.0", "-0"]) {
      const text = figureText(value(z, { formula: "pct_change" }));
      expect(text, z).toMatch(/^0(\.0)?%$/);
      expect(figureText(value(z, { formula: "pp_change", unit: "pp" })), z).toMatch(/^0(\.0)? points$/);
    }
  });

  it("the size is exactly formatValue's, so only the sign is added; levels, shares and dp_ values are unchanged", () => {
    const cases = [
      value("2.0", { formula: "pct_change" }),
      value("-7.7", { formula: "pct_change" }),
      value("-1.9", { formula: "pp_change", unit: "pp" }),
      value("93736", { formula: "diff", unit: "USD", currency: "USD", scale: "millions" }),
      value("-3.25", { formula: "diff", unit: "%", sourceDecimals: 2 }),
    ];
    for (const v of cases) {
      const plain = formatValue(v);
      expect(figureText(v)).toBe(v.value.startsWith("-") ? plain : `+${plain}`);
    }
    // Not a change: written exactly as before #131.
    for (const v of [
      value("23.9", { formula: "share" }),
      value("-4.2", { formula: "share" }),
      value("391035", { unit: "USD", currency: "USD", scale: "millions" }),
      value("-5.7"),
      value("4.1"),
    ])
      expect(figureText(v)).toBe(formatValue(v));
  });

  it("uses a true minus (U+2212), never a hyphen-minus, and never a plus on a fall", () => {
    for (const raw of ["-0.1", "-12.5", "-0.0004"]) {
      const text = figureText(value(raw, { formula: "pct_change", sourceDecimals: 4 }));
      expect(text.startsWith(MINUS)).toBe(true);
      expect(text).not.toMatch(/[-+]/);
    }
  });
});

// ---------------------------------------------------------------------------------------------------------------
// KeyFigure in the renderer: HTML, the popover and Markdown agree; ink only.

const library = fixtureLibrary();
function render(id: string) {
  const f = componentFixtures.find((x) => `${x.component}/${x.fixture}` === id);
  if (!f) throw new Error(`no fixture ${id}`);
  const result = renderPage(componentFixtureBundle(f), { library });
  return { doc: new JSDOM(result.article).window.document, md: result.markdown as string };
}

/** Every key figure as [label, shown figure] from HTML, and the same from Markdown's "- **label:** value…" lines. */
function keyFigures(doc: Document): [string, string][] {
  return [...doc.querySelectorAll(".key-figure")].map((k) => [
    k.querySelector("dt")?.textContent?.trim() ?? "",
    (k.querySelector(".key-figure__figure .source-ref")?.textContent ?? "").trim(),
  ]);
}
function markdownFigure(md: string, label: string): string | null {
  const line = md.split("\n").find((l) => l.startsWith(`- **${label}:** `));
  return line ? (line.slice(`- **${label}:** `.length).split(", ")[0] ?? null) : null;
}

describe("KeyFigure fixtures: the signed figure in HTML, popover and Markdown", () => {
  it("edge-cases: +2.0%, −7.7%, −1.9 points; Markdown gives the same text", () => {
    const { doc, md } = render("KeyFigure/edge-cases");
    const figures = Object.fromEntries(keyFigures(doc));
    expect(figures["Total net sales, change on fiscal 2023"]).toBe("+2.0%");
    expect(figures["Greater China net sales, change on fiscal 2023"]).toBe(`${MINUS}7.7%`);
    expect(figures["A fall in percentage points"]).toBe(`${MINUS}1.9 points`);
    for (const [label, shown] of keyFigures(doc)) expect(markdownFigure(md, label), label).toBe(shown);
  });

  it("the popover's accessible name names the figure as shown, with the true minus", () => {
    const { doc } = render("KeyFigure/edge-cases");
    for (const k of doc.querySelectorAll(".key-figure")) {
      const trigger = k.querySelector("button.source-ref");
      if (!trigger) continue;
      const panel = doc.getElementById(trigger.getAttribute("popovertarget") ?? "");
      expect(panel?.getAttribute("aria-label")).toBe(`Source for ${trigger.textContent}`);
      expect(panel?.getAttribute("aria-label")).not.toMatch(/-\d/);
    }
  });

  // KF-1 (minor): the trigger says "+2.0%" but the popover's value line under it says "2.0%"; a fall shows
  // "−7.7%" in both. The popover should repeat the signed figure for a change (or both should be unsigned).
  it("KF-1: a rise's popover value carries the same sign as the figure that opened it", () => {
    const { doc } = render("KeyFigure/edge-cases");
    for (const k of doc.querySelectorAll(".key-figure")) {
      const trigger = k.querySelector("button.source-ref");
      if (!trigger) continue;
      const panel = doc.getElementById(trigger.getAttribute("popovertarget") ?? "");
      expect(panel?.querySelector(".popover__value")?.textContent).toBe(trigger.textContent);
    }
  });

  it("every KeyFigure and KeyFigures fixture: HTML and Markdown show the same figure", () => {
    const ids = componentFixtures
      .filter((f) => f.component === "KeyFigure" || f.component === "KeyFigures")
      .map((f) => `${f.component}/${f.fixture}`);
    expect(ids.length).toBeGreaterThanOrEqual(4);
    for (const id of ids) {
      const { doc, md } = render(id);
      for (const [label, shown] of keyFigures(doc))
        if (shown) expect(markdownFigure(md, label), `${id}: ${label}`).toBe(shown);
    }
  });

  it("a signed figure is ink: no brand, highlight or inline colour anywhere in a key figure", () => {
    const { doc } = render("KeyFigure/edge-cases");
    for (const k of doc.querySelectorAll(".key-figure")) {
      expect(k.outerHTML).not.toMatch(/style=/);
      for (const el of k.querySelectorAll("[class]"))
        expect(el.getAttribute("class")).not.toMatch(/brand|highlight|crimson|negative|positive|fall|rise|down|up/i);
    }
    const css = readFileSync(join(repoRoot, "site/src/components/KeyFigure/KeyFigure.css"), "utf8");
    expect(css).not.toMatch(/--color-brand|--chart-highlight/);
  });
});

// ---------------------------------------------------------------------------------------------------------------
// The seven fixture pages at 1.2.3: only macro-release's two key figures changed in content. Re-rendered since at
// 1.3.0 (site chrome and font preloads around the article, fixture sign-off FP-11 and FP-12), 1.3.1 (the third
// font preload, FP-17), 1.3.2 (x labels that never overlap, FP-18) and 1.3.3 (the last of two phone labels,
// FP-19; tight labels wrap between words, FP-20); the stamp follows.

const PAGES_DIR = join(repoRoot, "pipeline", "fixtures", "pages");
const PAGES = ["earnings", "explainer", "macro-release", "major-report", "news-story", "policy-decision", "science"];
const read = (page: string, file: string) => readFileSync(join(PAGES_DIR, page, file), "utf8");

describe("fixture pages at renderer 1.2.3", () => {
  it("macro-release: the payroll changes are +0.1% and +0.6% in HTML and Markdown (O-1 closed)", () => {
    const doc = new JSDOM(read("macro-release", "index.html")).window.document;
    const figures = Object.fromEntries(keyFigures(doc));
    expect(figures["Nonfarm payrolls, change on the month"]).toBe("+0.1%");
    expect(figures["Nonfarm payrolls, change on a year earlier"]).toBe("+0.6%");
    const md = read("macro-release", "index.md");
    expect(markdownFigure(md, "Nonfarm payrolls, change on the month")).toBe("+0.1%");
    expect(markdownFigure(md, "Nonfarm payrolls, change on a year earlier")).toBe("+0.6%");
    // The level next to them is not signed; its change line stays in words.
    expect(figures["Unemployment rate"]).toBe("4.1%");
    expect(md).toContain("- **Unemployment rate:** 4.1%, down 0.1 points on September 2026");
  });

  it.each(PAGES)("%s: every key figure reads the same in HTML and Markdown, and a + only on a rise", (page) => {
    const doc = new JSDOM(read(page, "index.html")).window.document;
    const md = read(page, "index.md");
    const data = JSON.parse(read(page, "data.json"));
    for (const [label, shown] of keyFigures(doc)) {
      expect(markdownFigure(md, label), label).toBe(shown);
      const ref = doc.querySelector(`.key-figure:has(dt) .key-figure__figure`)?.getAttribute("data-ref");
      expect(ref).toBeTruthy();
    }
    for (const k of doc.querySelectorAll(".key-figure__figure")) {
      const ref = k.getAttribute("data-ref") ?? "";
      const text = k.querySelector(".source-ref")?.textContent ?? "";
      const dv = data.derived?.[ref];
      const isChange = dv && ["pct_change", "pp_change", "diff"].includes(dv.formula);
      if (text.startsWith("+")) expect(Number(dv?.value), ref).toBeGreaterThan(0);
      if (isChange && Number(dv.value) > 0) expect(text, ref).toMatch(/^\+/);
      if (isChange && Number(dv.value) < 0) expect(text, ref).toMatch(new RegExp(`^${MINUS}`));
      if (!isChange) expect(text, ref).not.toMatch(/^\+/);
    }
  });

  it.each(PAGES)("%s: stamped news-renderer 1.3.3 in HTML, Markdown and meta.json", (page) => {
    expect(read(page, "index.html")).toContain('<meta name="generator" content="news-renderer 1.3.3">');
    expect(read(page, "index.md")).toContain('generator: "news-renderer 1.3.3"');
    expect(JSON.parse(read(page, "meta.json")).renderer_version).toBe("1.3.3");
  });
});

// ---------------------------------------------------------------------------------------------------------------
// withScale: trying to break it.

describe("withScale: the subtitle names the scale the bare labels are shown in", () => {
  it.each<[string, number, string]>([
    // Appends when nothing is named.
    ["Net sales", 9, "Net sales, billions"],
    ["GDP, current US$, 2021 to 2025", 12, "GDP, current US$, 2021 to 2025, trillions"],
    // Already right: untouched, in any of its forms and cases.
    ["Net sales, US$ bn", 9, "Net sales, US$ bn"],
    ["Net sales, US$ BN", 9, "Net sales, US$ BN"],
    ["Net sales, US$bn", 9, "Net sales, US$bn"],
    ["Net sales, €bn", 9, "Net sales, €bn"],
    ["Revenue, billions of yen", 9, "Revenue, billions of yen"],
    ["Revenue, US$ billion", 9, "Revenue, US$ billion"],
    ["Revenue, USD mn", 6, "Revenue, USD mn"],
    // Replaced in the same form.
    ["Net sales, US$ m", 9, "Net sales, US$ bn"],
    ["Net sales, US$m", 9, "Net sales, US$bn"],
    ["Net sales, £m", 12, "Net sales, £trn"],
    ["Revenue (US$ m)", 9, "Revenue (US$ bn)"],
    ["Revenue, USD mn", 9, "Revenue, USD bn"],
    ["Net sales, US$ Bn", 12, "Net sales, US$ trn"],
    ["Millions of US$, 2024", 9, "Billions of US$, 2024"],
    ["Revenue in millions of yen", 12, "Revenue in trillions of yen"],
    ["GDP, US$ trillion", 9, "GDP, US$ billion"],
    ["Lending, US$ m, to firms", 9, "Lending, US$ bn, to firms"],
    // Words that merely contain a scale word are left alone.
    ["Bank lending, km of road", 9, "Bank lending, km of road, billions"],
    ["Billionaires' wealth, US$", 12, "Billionaires' wealth, US$, trillions"],
    ["Millionth customer", 9, "Millionth customer, billions"],
    ["Revenue, US$ m, from 1m users", 9, "Revenue, US$ bn, from 1m users"],
    ["Mumbai, Kolkata and Bangalore, ₹", 9, "Mumbai, Kolkata and Bangalore, ₹, billions"],
    // Exponent 0 (percentages, under a million) never touches anything.
    ["M&A, US$ m", 0, "M&A, US$ m"],
  ])("%j at 10^%d → %j", (subtitle, exp, expected) => {
    expect(withScale(subtitle, exp)).toBe(expected);
  });

  it("is idempotent: applying it to its own output changes nothing", () => {
    for (const [s, e] of [
      ["Net sales, US$ m", 9],
      ["Net sales", 12],
      ["Millions of US$", 9],
      ["GDP, US$ trillion", 6],
    ] as const)
      expect(withScale(withScale(s, e), e)).toBe(withScale(s, e));
  });

  // WS-1 (major): one- and two-letter abbreviations (k, m, mn, also matched in upper case) are taken as scale words
  // wherever they stand as a word, so a writer's subtitle is rewritten into nonsense. Before #131 a false match only
  // stopped ", billions" being appended; now it replaces the writer's text.
  it.each<[string, number, string]>([
    ["10-K filings, US$ m", 9, "10-K filings, US$ bn"], // SEC Form 10-K: "10-bn filings"
    ["M&A deal value, US$ m", 9, "M&A deal value, US$ bn"], // "bn&A deal value"
    ["Sales in MN and WI, US$ m", 9, "Sales in MN and WI, US$ bn"], // Minnesota: "Sales in bn and WI"
    ["M-Pesa flows, KES m", 9, "M-Pesa flows, KES bn"], // "bn-Pesa"
    ["Vitamin K sales, US$ m", 9, "Vitamin K sales, US$ bn"], // "Vitamin bn sales"
    ["Floor area, million m²", 9, "Floor area, billion m²"], // square metres: "billion bn²"
    ["Distance flown, m", 9, "Distance flown, m, billions"], // metres: "Distance flown, bn"
  ])("WS-1: %j at 10^%d keeps the writer's other words: %j", (subtitle, exp, expected) => {
    expect(withScale(subtitle, exp)).toBe(expected);
  });

  // WS-2 (minor): every scale word in the subtitle is replaced, not only the one naming the plotted unit, so a
  // second scale word or a name containing one changes meaning.
  it.each<[string, number, string]>([
    ["Revenue, US$ m; staff, thousands", 9, "Revenue, US$ bn; staff, thousands"],
    ["Thousand Oaks home sales, US$ m", 9, "Thousand Oaks home sales, US$ bn"],
    ["Lending, US$ m, to firms with over a thousand staff", 9, "Lending, US$ bn, to firms with over a thousand staff"],
  ])("WS-2: %j at 10^%d replaces only the unit's scale word: %j", (subtitle, exp, expected) => {
    expect(withScale(subtitle, exp)).toBe(expected);
  });

  // WS-3 (minor): an all-capitals long form keeps only its first capital ("MILLIONS" → "BillionS").
  it("WS-3: an all-capitals scale word is replaced in capitals", () => {
    expect(withScale("MILLIONS OF US$", 9)).toBe("BILLIONS OF US$");
  });

  it("ChoroplethMap/edge-cases: subtitle in trn over trn legend; both tables keep US$ millions as reported", () => {
    const { doc, md } = render("ChoroplethMap/edge-cases");
    const fig = doc.getElementById("sizes-title")?.closest("figure");
    expect(fig?.querySelector(".figure-frame__subtitle")?.textContent).toBe("Synthetic amounts, 2024, US$ trn");
    // The legend's bare edges are in trillions (1,250,000 million = 1.25 trn).
    const edges = [...(fig?.querySelectorAll(".choropleth__edge") ?? [])].map((e) => e.textContent);
    expect(edges).toEqual(["0.002", "0.02", "1"]);
    // Every table in the figure states its own unit, so the subtitle's "trn" never labels the source values.
    const tables = fig?.querySelectorAll("table") ?? [];
    expect(tables.length).toBe(2);
    for (const t of tables) {
      expect(t.querySelector(".data-table__unit")?.textContent).toBe("US$ millions");
      expect(t.querySelector("td")?.textContent).toBe("1,250,000");
    }
    // Markdown has no legend, only the source values: its subtitle keeps the writer's "US$ m", matching its table.
    expect(md).toContain("Synthetic amounts, 2024, US$ m\n\n| Country | Synthetic amount (US$ millions) |");
    expect(md).toContain("| China | 1250000 |");
  });
});
