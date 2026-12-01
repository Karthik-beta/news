// Component tester's checks on the seven fixture pages of #17 (news-component-testing; Development Plan 3.5), on the
// bundles Plate rendered into pipeline/fixtures/pages/<page>/. No build and no browser: the bundle's own files.
//   Data fidelity  every figure on the page traces to data.json by value: the popover's full value is a data point
//                  exactly, the figure next to it is that point rounded, every [data-ref] (cited figures, key figures,
//                  table cells, chart rows) shows its own point, the chart CSVs hold the points as published, and no
//                  digit is left in the text that is not a reference's value, a period, a context line or a quote.
//   Source data    data.json's points are the recorded source files' values at their locators (SEC XBRL facts, BLS,
//                  World Bank and Bank of Canada JSON), so no number was typed between the source and the page.
//   Sources panel  every source cited is listed once, every #source- link lands, every link is https.
//   Copy           the Copy's strings (page.oui, title, summary, fly title) hold no digit outside a {ref}.
//   Formatting     true minus, dates and fiscal periods as design/content-style.md writes them, currency symbols.
// Defects found are `it.fails` with their finding id (src/../pipeline/fixtures/SIGNOFF.md): fixing one flips the test
// to a failure, so the fixer turns it into a plain `it`.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { JSDOM } from "jsdom";
import { describe, expect, it } from "vitest";
import { repoRoot } from "../support/tokens";

const PAGES_DIR = join(repoRoot, "pipeline", "fixtures", "pages");
const CONNECTOR_FIXTURES = join(repoRoot, "cli", "crates", "news-connectors", "tests", "fixtures");
const PAGES = ["earnings", "explainer", "macro-release", "major-report", "news-story", "policy-decision", "science"];

interface Point {
  label: string;
  value: string | null;
  value_text?: string | null;
  unit: string;
  currency: string | null;
  period: string;
  source: string;
  locator?: Record<string, unknown>;
}
interface Derived {
  label: string;
  value: string;
  unit: string;
  currency: string | null;
}
interface PageData {
  points: Record<string, Point>;
  derived: Record<string, Derived>;
  periods: Record<string, { label: string }>;
  context: Record<string, { text: string }>;
  quotes: Record<string, { text: string; source: string }>;
  series: Record<string, { points: { period: string; point: string | null }[] }>;
}
interface Sources {
  sources: Record<string, { title: string; url: string; publisher: string; retrieved_at: string; short: string }>;
}

const read = (page: string, file: string) => readFileSync(join(PAGES_DIR, page, file), "utf8");
const json = <T>(page: string, file: string) => JSON.parse(read(page, file)) as T;
const dom = (page: string) => new JSDOM(read(page, "index.html")).window.document;

/** Every value a reference can show: data points and derived values, by id. */
function values(data: PageData): Map<string, { label: string; value: number; unit: string; currency: string | null }> {
  const out = new Map<string, { label: string; value: number; unit: string; currency: string | null }>();
  for (const [id, p] of Object.entries(data.points)) {
    if (p.value !== null) out.set(id, { label: p.label, value: Number(p.value), unit: p.unit, currency: p.currency });
  }
  for (const [id, d] of Object.entries(data.derived)) {
    out.set(id, { label: d.label, value: Number(d.value), unit: d.unit, currency: d.currency });
  }
  return out;
}

const SCALE: Record<string, number> = { trn: 1e12, bn: 1e9, m: 1e6, k: 1e3 };

/**
 * A figure as the page shows it ("$391.0bn", "−$210.4bn", "4.1%", "337.511", "29,298,013,000,000 current US$") read
 * back to a number and the step its last digit stands for. Null when the text holds no figure. Written here, apart
 * from site/src/format, so the check does not trust the code it checks.
 */
function readFigure(text: string): { value: number; step: number; sign: -1 | 1 } | null {
  const t = text.replace(/\u00a0/g, " ").trim();
  // The first figure in the text: "Down 0.1 points on September 2026" reads as 0.1.
  const m =
    /(?<![\w.])([−+-])?\s*(?:[A-Z]{0,2}\$|[€£¥₹₩])?\s*(\d{1,3}(?:,\d{3})+|\d+)(?:\.(\d+))?\s*(trn|bn|m|k)?(?![a-z])/.exec(
      t,
    );
  if (!m) return null;
  const [, signText, whole, frac = "", suffix] = m;
  const scale = suffix ? SCALE[suffix] : 1;
  const value = Number(`${whole.replace(/,/g, "")}.${frac || "0"}`) * scale;
  return { value, step: 10 ** -frac.length * scale, sign: signText === "−" || signText === "-" ? -1 : 1 };
}

/** The shown figure is the point rounded to the digits shown (half a step either way), sign aside. */
function expectRoundedFrom(shown: string, value: number, where: string) {
  const f = readFigure(shown);
  expect(f, `${where}: "${shown}" is a figure`).not.toBeNull();
  if (!f) return;
  expect(Math.abs(f.value - Math.abs(value)), `${where}: "${shown}" is ${value} rounded`).toBeLessThanOrEqual(
    f.step / 2 + Math.abs(value) * 1e-12,
  );
}

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
/** "2026-10-29" as "29 October 2026" (content-style.md, full dates); anything else unchanged. */
function longDate(label: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(label);
  return m ? `${Number(m[3])} ${MONTHS[Number(m[2]) - 1]} ${m[1]}` : label;
}
/** "2026-10-29" or "29 October 2026" as "29 Oct 2026" (short dates in tables, lists and axes). */
function shortDate(label: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(label);
  if (m) return `${Number(m[3])} ${MONTHS[Number(m[2]) - 1].slice(0, 3)} ${m[1]}`;
  const w = /^(\d{1,2}) ([A-Z][a-z]+) (\d{4})$/.exec(label);
  return w && MONTHS.includes(w[2]) ? `${w[1]} ${w[2].slice(0, 3)} ${w[3]}` : label;
}
const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Text of an element without its popover panels (the trigger's own figure). */
function ownText(el: Element): string {
  const copy = el.cloneNode(true) as Element;
  for (const p of copy.querySelectorAll("[popover]")) p.remove();
  return (copy.textContent ?? "").replace(/\s+/g, " ").trim();
}

describe.each(PAGES)("fixture page %s", (page) => {
  const data = json<PageData>(page, "data.json");
  const sources = json<Sources>(page, "sources.json");
  const meta = json<{ title: string; summary: string; fly_title: string; data_ids: string[] }>(page, "meta.json");
  const doc = dom(page);
  const article = doc.querySelector("article");
  const vals = values(data);

  it("has one article with a headline, standfirst and sources panel", () => {
    expect(article).not.toBeNull();
    expect(doc.querySelectorAll("article h1")).toHaveLength(1);
    expect(doc.querySelector("article .text-standfirst")).not.toBeNull();
    expect(doc.querySelector("article .article__sources")).not.toBeNull();
  });

  it("every source popover's full value is a data point exactly, and its trigger shows that point rounded", () => {
    const panels = [...doc.querySelectorAll("article [popover].popover")].filter((p) =>
      p.querySelector(".popover__value"),
    );
    for (const panel of panels) {
      const full = panel.querySelector(".popover__value")?.textContent ?? "";
      const line = panel.querySelector(".popover__line")?.textContent ?? "";
      const f = readFigure(full);
      expect(f, `popover value "${full}"`).not.toBeNull();
      if (!f) continue;
      // The point whose label opens the popover's first line and whose value is the full value (sign as published).
      const match = [...vals.entries()].filter(
        ([, v]) => line.startsWith(v.label) && Math.abs(Math.abs(v.value) - f.value) <= f.step / 2,
      );
      expect(match.length, `"${full}" (${line}) is a value in data.json`).toBeGreaterThan(0);
      const trigger = doc.querySelector(`[popovertarget="${panel.id}"]`);
      expect(trigger, `trigger of ${panel.id}`).not.toBeNull();
      if (trigger && match[0]) expectRoundedFrom(ownText(trigger), match[0][1].value, `trigger of ${panel.id}`);
    }
  });

  it("every element with a data-ref shows its own reference's value", () => {
    for (const el of doc.querySelectorAll("article [data-ref]")) {
      const ref = el.getAttribute("data-ref") ?? "";
      if (ref.startsWith("pd_")) {
        // The period's label, or, for a dated label, the date as content-style.md writes it (chart events: "29 Oct
        // 2026"). Whether an ISO label may be shown at all is FP-2, below.
        const label = data.periods[ref]?.label ?? "";
        expect(ownText(el), ref).toMatch(
          new RegExp(`(${escapeRe(label)}|${escapeRe(longDate(label))}|${escapeRe(shortDate(label))})$`),
        );
        continue;
      }
      if (ref.startsWith("sr_")) {
        // A sparkline: its name gives the series' first and last values ("… 3.7% to 4.1%").
        const series = data.series[ref];
        expect(series, `${ref} is in data.json`).toBeDefined();
        const ends = (el.getAttribute("aria-label") ?? "").split(":").pop()?.split(" to ") ?? [];
        const pts = (series?.points ?? []).filter((p) => p.point);
        expect(ends).toHaveLength(2);
        expectRoundedFrom(ends[0], Number(data.points[pts[0].point as string].value), `${ref} first`);
        expectRoundedFrom(ends[1], Number(data.points[pts[pts.length - 1].point as string].value), `${ref} last`);
        continue;
      }
      if (ref.startsWith("cx_")) {
        expect(data.context[ref], `${ref} is in data.json`).toBeDefined();
        expect(ownText(el)).toContain(data.context[ref]?.text);
        continue;
      }
      if (ref.startsWith("q_")) {
        expect(data.quotes[ref], `${ref} is in data.json`).toBeDefined();
        expect(ownText(el).replace(/\s+/g, " ")).toContain(data.quotes[ref]?.text.replace(/\s+/g, " "));
        continue;
      }
      const v = vals.get(ref);
      expect(v, `${ref} is in data.json`).toBeDefined();
      if (!v) continue;
      // A period next to the figure ("October 2026 4.1%") is the period's label, not the figure.
      let text = ownText(el);
      for (const p of Object.values(data.periods)) text = text.split(p.label).join(" ").trim();
      // Chart marks (bars, column fills) carry no text: their values are the island rows, checked below.
      if (text === "" && /bar-chart__bar|column-chart__fill/.test(el.getAttribute("class") ?? "")) continue;
      // Column labels are scaled to the chart's unit: FP-4, below.
      if (el.matches(".column-chart__value")) continue;
      expectRoundedFrom(text, v.value, ref);
      // A change word agrees with the sign of the value it reports.
      if (/^Up\b/.test(text)) expect(v.value, `${ref}: "${text}"`).toBeGreaterThan(0);
      if (/^Down\b/.test(text)) expect(v.value, `${ref}: "${text}"`).toBeLessThan(0);
      if (/^Unchanged\b/.test(text)) expect(v.value, `${ref}: "${text}"`).toBe(0);
      // So does a plus sign (a key figure whose value is a change: "+0.1%"). A minus is not checked: a page may
      // show a cost as a deduction ("−$210.4bn" for costs of 210,352,000,000).
      if (/^\+/.test(text)) expect(v.value, `${ref}: "${text}"`).toBeGreaterThan(0);
    }
  });

  it("every chart row an island draws shows its own data point", () => {
    for (const island of doc.querySelectorAll("article [data-island][data-props]")) {
      const props = JSON.parse(island.getAttribute("data-props") ?? "{}") as {
        rows?: { ref?: string; value?: string }[];
      };
      for (const row of props.rows ?? []) {
        if (!row.ref || !row.value) continue;
        const v = vals.get(row.ref);
        expect(v, `${row.ref} is in data.json`).toBeDefined();
        if (v) expectRoundedFrom(row.value, v.value, `chart row ${row.ref}`);
      }
    }
  });

  it("every chart CSV holds data.json's values as published", () => {
    let dir: string[] = [];
    try {
      dir = readdirSync(join(PAGES_DIR, page, "charts")).filter((f) => f.endsWith(".csv"));
    } catch {
      return; // no charts on this page
    }
    const published = new Set(
      [...Object.values(data.points)].flatMap((p) => [p.value, p.value_text].filter((v): v is string => !!v)),
    );
    for (const v of Object.values(data.derived)) published.add(v.value);
    for (const file of dir) {
      const rows = read(page, `charts/${file}`).trim().split(/\r?\n/).slice(1);
      expect(rows.length, file).toBeGreaterThan(0);
      for (const row of rows) {
        // The last fields are values; labels may be quoted and hold commas.
        const cells =
          row.match(/("([^"]|"")*"|[^,]*)(,|$)/g)?.map((c) => c.replace(/,$/, "").replace(/^"|"$/g, "")) ?? [];
        for (const cell of cells.slice(1).filter((c) => /^-?\d/.test(c))) {
          expect(published.has(cell), `${file}: ${cell} is a value in data.json`).toBe(true);
        }
      }
    }
  });

  it("no digit is left in the page's text that is not a reference's value, a period, a context line or a quote", () => {
    const copy = article?.cloneNode(true) as Element;
    // Code-made places: figures with a reference, their popovers, charts and tables (checked above), the sources
    // panel (dates from sources.json, checked below), the byline and "Data as of" (from sources.json, checked in
    // "the fixed base of an article page").
    for (const el of copy.querySelectorAll(
      "[popover], [data-ref], .source-ref, .cited, figure, .article__sources, .page-meta, svg, .key-figure__figure",
    )) {
      el.remove();
    }
    let rest = (copy.textContent ?? "").replace(/\s+/g, " ");
    const allowed = [
      ...Object.values(data.periods).map((p) => p.label),
      ...Object.values(data.context).map((c) => c.text),
      ...Object.values(data.quotes).map((q) => q.text.replace(/\s+/g, " ")),
    ].sort((a, b) => b.length - a.length);
    for (const s of allowed) rest = rest.split(s).join(" ");
    expect(rest.match(/\S*\d\S*/g) ?? [], "digits not from a reference").toEqual([]);
  });

  it("the sources panel lists every cited source once, and every #source- link lands on it", () => {
    const listed = [...doc.querySelectorAll(".article__source-list > li")].map((li) => li.id.replace(/^source-/, ""));
    expect(new Set(listed).size, "each source once").toBe(listed.length);
    for (const id of listed) expect(sources.sources[id], `${id} is in sources.json`).toBeDefined();
    const cited = new Set([
      ...meta.data_ids.map((id) => data.points[id]?.source).filter(Boolean),
      ...Object.values(data.quotes).map((q) => q.source),
    ]);
    for (const id of cited) expect(listed, `cited source ${id} is listed`).toContain(id);
    for (const a of doc.querySelectorAll('article a[href^="#"]')) {
      const target = a.getAttribute("href")?.slice(1) ?? "";
      expect(doc.getElementById(target), `#${target} exists`).not.toBeNull();
    }
    for (const li of doc.querySelectorAll(".article__source-list > li")) {
      const src = sources.sources[li.id.replace(/^source-/, "")];
      expect(li.querySelector("a")?.getAttribute("href")).toBe(src?.url);
      expect(li.textContent).toContain(src?.publisher);
    }
  });

  it("every link off the page is https; the rest are the bundle's own files and the fixed base's site pages", () => {
    // Fix round 2 (FP-6): the fixed base links index.md and data.json, the report form, the method page and the
    // page's category hubs (page.json). Nothing else on the site is linked.
    const site = new Set([
      "/report/",
      "/methodology/",
      ...json<{ categories: string[] }>(page, "page.json").categories.map((c) => `/${c}`),
    ]);
    for (const a of doc.querySelectorAll("article a[href]")) {
      const href = a.getAttribute("href") ?? "";
      if (href.startsWith("#") || site.has(href)) continue;
      if (/^(charts\/[a-z0-9-]+\.(csv|json)|index\.md|data\.json)$/.test(href)) {
        readFileSync(join(PAGES_DIR, page, href)); // the file is in the bundle
        continue;
      }
      expect(href, "https link").toMatch(/^https:\/\//);
    }
  });

  it("the document title is the headline, and the description the standfirst", () => {
    const h1 = ownText(doc.querySelector("article h1") as Element);
    expect(doc.title).toBe(h1);
    const standfirst = ownText(doc.querySelector("article .text-standfirst") as Element);
    expect(doc.querySelector('meta[name="description"]')?.getAttribute("content")).toBe(standfirst);
  });

  it("the Copy has no digit outside a reference", () => {
    const strings = [...read(page, "page.oui").matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
    for (const s of [...strings, meta.title, meta.summary, meta.fly_title]) {
      const bare = s
        .replace(/https:\/\/\S+/g, "")
        .replace(/\{[a-z]+_[a-z0-9_]+\}/g, "")
        .replace(/\b(dp|dv|sr|pd|q|cx)_[a-z0-9_]+\b/g, "");
      expect(bare, `"${s}"`).not.toMatch(/\d/);
    }
  });

  it("negative figures use the true minus sign, never a hyphen", () => {
    const text = ownText(article as Element);
    expect(text.match(/(^|[\s(])-\$?\d/g) ?? []).toEqual([]);
  });
});

/** Visible text of an article without its tables (tables use short dates by design). */
const proseText = (page: string) => {
  const copy = dom(page).querySelector("article")?.cloneNode(true) as Element;
  for (const el of copy.querySelectorAll("[popover], table, [data-props]")) el.remove();
  return (copy.textContent ?? "").replace(/\s+/g, " ");
};

describe("dates and periods as design/content-style.md writes them", () => {
  // "Full dates: day month year, no comma: 1 November 2024"; "Fiscal periods as the company labels them. Apple:
  // 'fiscal 2024'". An ISO date or interval is never shown to a reader.
  const clean = PAGES.filter((p) => p !== "earnings" && p !== "policy-decision");
  it.each(clean)("%s shows no ISO date", (page) => {
    expect(proseText(page).match(/\d{4}-\d{2}-\d{2}/g) ?? []).toEqual([]);
  });
  // FP-1: earnings shows its fiscal year as "2023-10-01/2024-09-28" (headline popovers, standfirst, prose, chart
  // subtitles, table head) where content-style.md asks for "fiscal 2024".
  it("FP-1 earnings shows its fiscal year as Apple labels it, not an ISO interval", () => {
    expect(proseText("earnings").match(/\d{4}-\d{2}-\d{2}/g) ?? []).toEqual([]);
    expect(proseText("earnings")).toContain("fiscal 2024");
  });
  // FP-2: policy-decision shows "2025-10-30", "2026-10-29", "since 2023-07-13" (standfirst, decision, context line,
  // timeline, chart subtitle) where content-style.md asks for "30 October 2025".
  it("FP-2 policy-decision shows its dates as day month year", () => {
    expect(proseText("policy-decision").match(/\d{4}-\d{2}-\d{2}/g) ?? []).toEqual([]);
  });
});

describe("currency figures carry their currency", () => {
  // content-style.md, Currencies: a money figure always shows its currency. The World Bank's indicator is in current
  // US dollars ("current US$"), but data.json's point has currency null, so the page shows "30.8trn" with no "$".
  it("FP-3 major-report shows America's GDP as a dollar figure", () => {
    const h1 = dom("major-report").querySelector("article h1")?.textContent ?? "";
    expect(h1).toMatch(/\$30\.8trn/);
  });
  it("earnings shows US dollar figures with $", () => {
    expect(dom("earnings").querySelector("article h1")?.textContent).toMatch(/\$93\.7bn.*\$391\.0bn/);
  });
});

describe("the fixed base of an article page", () => {
  // design/layout.md, "Page templates": every article page shows fly title, headline, standfirst, byline, "Data as
  // of", categories, key figures, sources panel, "Report an error", Markdown and JSON links. ADR 0013: "The byline,
  // 'Data as of', the sources list and the disclaimer are code's". The rendered bundles carry the fly title, headline,
  // standfirst, sources and disclaimer, but no byline, "Data as of" (PageMeta) or links to the page's Markdown and
  // JSON, on any of the seven pages.
  it.each(PAGES)('FP-6 %s shows the byline and "Data as of" under the standfirst', (page) => {
    const head = dom(page).querySelector("article .article__head")?.textContent ?? "";
    expect(head).toMatch(/Data as of \d{1,2} [A-Z][a-z]+ \d{4}/);
  });
  // Fix round 2 (builder): the date is code's, the latest retrieval in sources.json; the only digits .page-meta holds.
  it.each(PAGES)(
    'FP-6 %s dates "Data as of" by its latest source retrieval, and links its Markdown and JSON',
    (page) => {
      const doc = dom(page);
      const latest = Object.values(
        json<{ sources: Record<string, { retrieved_at: string }> }>(page, "sources.json").sources,
      )
        .map((s) => s.retrieved_at.slice(0, 10))
        .sort()
        .at(-1);
      const meta = doc.querySelector("article .article__head .page-meta");
      expect(meta?.querySelector("time")?.getAttribute("datetime")).toBe(latest);
      expect((meta?.textContent ?? "").replace(/Data as of \d{1,2} [A-Z][a-z]+ \d{4}/, "")).not.toMatch(/\d/);
      const hrefs = [...doc.querySelectorAll("article .article__sources a")].map((a) => a.getAttribute("href"));
      expect(hrefs).toEqual(expect.arrayContaining(["index.md", "data.json", "/report/"]));
    },
  );
});

describe("chart labels state their scale", () => {
  // content-style.md: "The unit appears once, in the subtitle; axis ticks then carry bare numbers." The major-report
  // column chart labels its columns "23.7" … "30.8" and its axis "10 20 30 40" (trillions of US dollars), but the
  // subtitle says only "GDP, current US$, 2021 to 2025": read as written, GDP was 23.7 dollars.
  it("FP-4 major-report: a column label scaled away from the data names its scale in the subtitle", () => {
    const doc = dom("major-report");
    const data = json<PageData>("major-report", "data.json");
    const figure = doc.querySelector("figure:has(.column-chart__value)") as Element;
    const subtitle = figure.querySelector(".figure-frame__subtitle")?.textContent ?? "";
    for (const label of figure.querySelectorAll(".column-chart__value[data-ref]")) {
      const value = Number(data.points[label.getAttribute("data-ref") as string].value);
      const shown = readFigure(label.textContent ?? "");
      const scaled = shown && Math.abs(shown.value - value) > shown.step;
      if (scaled) expect(subtitle, `"${label.textContent}" for ${value}`).toMatch(/trillion|trn|billion|bn|million/);
    }
  });
});

describe("data.json's points are the recorded source files' values", () => {
  /** `$.a.b[0]['c']` on a parsed JSON value. Only the path forms the locators use. */
  function at(root: unknown, path: string): unknown {
    let cur: unknown = root;
    for (const m of path.slice(1).matchAll(/\.([A-Za-z_$][\w$-]*)|\[(\d+)\]|\['([^']+)'\]/g)) {
      const key = m[1] ?? m[3] ?? Number(m[2]);
      cur = (cur as Record<string | number, unknown>)?.[key];
    }
    return cur;
  }
  // The recorded file each source's points were parsed from (cli/crates/news-fixer/tests/fixture_pages.rs).
  const RECORDED: Record<string, string> = {
    src_bls_cpi: "bls/CUUR0000SA0.json",
    src_bls_cps: "bls/LNS14000000.json",
    src_bls_ces: "bls/CES0000000001.json",
    src_boc_rate: "boc-valet/B114039-history.json",
    src_wb_wdi: "worldbank/GDP.USA-history.json",
  };
  const SEC = JSON.parse(readFileSync(join(repoRoot, "site/tests/support/sec/aapl-fy2024-companyfacts.json"), "utf8"));
  const cases = PAGES.flatMap((page) =>
    Object.entries(json<PageData>(page, "data.json").points).map(([id, p]) => [page, id, p] as const),
  );
  it.each(cases)("%s %s", (_page, id, p) => {
    if (p.source === "src_aapl_10k") {
      // SEC companyfacts as recorded (site/tests/support/sec/), which the Fixer test puts back in the API's shape.
      const fact = SEC.facts[String(p.locator?.tag)];
      expect(fact, `${p.locator?.tag} in the recorded companyfacts`).toBeDefined();
      expect(String(fact.val), id).toBe(p.value);
      expect(p.locator?.accn).toBe(SEC.accn);
      return;
    }
    const file = RECORDED[p.source];
    expect(file, `a recorded file for ${p.source}`).toBeDefined();
    const raw = JSON.parse(readFileSync(join(CONNECTOR_FIXTURES, file), "utf8"));
    const path = String(p.locator?.path ?? "");
    const recorded = at(raw, path);
    expect(recorded, `${id}: something at ${path}`).not.toBeUndefined();
    // As published: the same digits (BLS and Valet send strings, the World Bank a number).
    expect(String(recorded), `${id} at ${path}`).toBe(p.value_text ?? p.value);
  });
});

// Re-test after fix rounds 1 and 2 (second tester, 29 November 2026). The fixed base (FP-6) is checked against the
// spec's own words and the bundle's data, not against the renderer's constants; the bundles against a fresh render.
describe("re-test: the bundles are what the renderer makes today", () => {
  it.each(PAGES)("%s: index.html, index.md and every chart file equal a fresh render of its inputs", async (page) => {
    const { renderPage } = await import("../../src/renderer/render");
    const { SHELL_ASSETS } = await import("../../src/renderer/assets");
    const copy = json<{ copy: { fly_title: string; headline: string; summary: string } }>(page, "copy.json").copy;
    const { files } = renderPage(
      {
        oui: read(page, "page.oui"),
        data: json(page, "data.json"),
        sources: json(page, "sources.json"),
        head: { flyTitle: copy.fly_title, headline: copy.headline, summary: copy.summary },
        categories: json<{ categories: string[] }>(page, "page.json").categories,
      },
      {
        assets: SHELL_ASSETS,
        // As Plate is called: the brief's rules.disclaimer, which Fixer sets from the categories and page type.
        disclaimer:
          ({ "not-investment-advice": "investment", "not-medical-advice": "medical" }[
            String(
              JSON.parse(readFileSync(join(repoRoot, "pipeline/fixtures/briefs", `${page}.json`), "utf8")).rules
                ?.disclaimer,
            )
          ] as "investment" | "medical" | undefined) ?? null,
      },
    );
    expect(Object.keys(files)).toEqual(expect.arrayContaining(["index.html", "index.md"]));
    for (const [file, body] of Object.entries(files)) expect(read(page, file), `${page}/${file}`).toBe(body);
  });

  it.each(PAGES)("%s is stamped with the current renderer version (the island guard's key)", async (page) => {
    const { RENDERER_VERSION, rendererTag } = await import("../../src/renderer/version");
    expect(dom(page).querySelector("article")?.getAttribute("data-renderer")).toBe(rendererTag());
    expect(json<{ renderer_version: string }>(page, "meta.json").renderer_version).toBe(RENDERER_VERSION);
  });
});

describe("re-test: the fixed base under the standfirst and after the sources (FP-6)", () => {
  // The taxonomy seed, read from the Rust source the database is seeded from: (parent, slug, name).
  const seed = [
    ...readFileSync(join(repoRoot, "cli/crates/news-clerk/src/rules.rs"), "utf8").matchAll(
      /\((None|Some\("([a-z-]+)"\)), "([a-z-]+)", "([^"]+)"\)/g,
    ),
  ].map((m) => ({ parent: m[2] ?? null, slug: m[3], name: m[4] }));

  it("the taxonomy seed was read", () => {
    expect(seed.length).toBeGreaterThanOrEqual(8);
  });

  it.each(PAGES)("%s: the byline is the agreed wording and links the method page and the author", (page) => {
    const meta = dom(page).querySelector("article .article__head .page-meta");
    const line = meta?.querySelector(".page-meta__line");
    // design/components.md, "Byline and meta", line 1, word for word.
    expect(line?.textContent?.replace(/\s+/g, " ").trim()).toBe(
      "Built with Claude (AI) · Automated checks · Run by Karthik",
    );
    const links = [...(line?.querySelectorAll("a") ?? [])].map((a) => [a.textContent, a.getAttribute("href")]);
    expect(links).toEqual([
      ["Built with Claude (AI) · Automated checks", "/methodology/"],
      ["Karthik", expect.stringMatching(/^https:\/\//)],
    ]);
    // It sits under the standfirst, inside the head.
    expect(meta?.previousElementSibling?.matches(".text-standfirst")).toBe(true);
  });

  it.each(PAGES)('%s: "Data as of" shows the latest retrieval date of the sources it lists, as a full date', (page) => {
    const doc = dom(page);
    const all = json<Sources>(page, "sources.json").sources;
    const listed = [...doc.querySelectorAll(".article__source-list > li")].map((li) => li.id.replace(/^source-/, ""));
    // content-style.md: the latest retrieval date of the *page's* sources. The renderer takes every source in
    // sources.json, so the two agree only while sources.json holds exactly the sources the page lists.
    expect(new Set(listed)).toEqual(new Set(Object.keys(all)));
    const latest = listed
      .map((id) => all[id].retrieved_at.slice(0, 10))
      .sort()
      .at(-1) as string;
    const line = doc.querySelectorAll("article .page-meta .page-meta__line")[1];
    expect(line?.textContent?.trim()).toBe(`Data as of ${longDate(latest)}.`);
    expect(line?.querySelector("time")?.getAttribute("datetime")).toBe(latest);
    // The reader can check it: it is the latest "Retrieved …" date the source popovers show.
    const retrieved = [...doc.querySelectorAll("article .popover__meta")]
      .map((m) => /^Retrieved (.+)$/.exec(m.textContent?.trim() ?? "")?.[1])
      .filter(Boolean);
    if (retrieved.length > 0) expect(retrieved).toContain(longDate(latest));
  });

  // FP-7: science's category "science/space" is not in the taxonomy seed (only "science" is), so its "Space" link
  // points at a hub that the taxonomy does not have.
  const hubsInSeed = PAGES.filter((p) => p !== "science");
  it("FP-7 science: its category is in the taxonomy seed, so its topic link has a hub", () => {
    expectTopicsFromSeed("science");
  });
  it.each(hubsInSeed)("%s: the categories link to their hubs, named as the taxonomy seed names them", (page) => {
    expectTopicsFromSeed(page);
  });
  function expectTopicsFromSeed(page: string) {
    const categories = json<{ categories: string[] }>(page, "page.json").categories;
    const topics = dom(page).querySelector("article .page-meta ul.page-meta__topics");
    expect(topics?.getAttribute("aria-label")).toBe("Topics");
    const links = [...(topics?.querySelectorAll("a") ?? [])].map((a) => ({
      name: a.textContent,
      href: a.getAttribute("href"),
    }));
    expect(links).toHaveLength(categories.length);
    categories.forEach((slug, i) => {
      const parts = slug.split("/");
      const leaf = seed.find((t) => t.slug === parts.at(-1) && t.parent === (parts.at(-2) ?? null));
      expect(leaf, `${slug} is in the taxonomy seed`).toBeDefined();
      // ADR 0010: a category hub lives at /<slug>.
      expect(links[i]).toEqual({ name: leaf?.name, href: `/${slug}` });
    });
  }

  it.each(PAGES)("%s: the sources section ends with the actions row in the spec's order and words", (page) => {
    const row = dom(page).querySelector("article .article__sources ul.sources-panel__actions");
    // design/components.md, "Sources panel": "Report an error", "Read as Markdown", "Page data (JSON)", "How these
    // pages are made"; the two files are this bundle's own, served beside index.html.
    expect([...(row?.querySelectorAll("a") ?? [])].map((a) => [a.textContent, a.getAttribute("href")])).toEqual([
      ["Report an error", "/report/"],
      ["Read as Markdown", "index.md"],
      ["Page data (JSON)", "data.json"],
      ["How these pages are made", "/methodology/"],
    ]);
    expect(row?.previousElementSibling?.matches(".article__source-list")).toBe(true);
  });

  it.each(PAGES)("%s: index.md carries the same byline, date and topics under its standfirst", (page) => {
    const doc = dom(page);
    const date = /Data as of (\d{1,2} [A-Z][a-z]+ \d{4})/.exec(
      doc.querySelector("article .page-meta")?.textContent ?? "",
    );
    expect(date).not.toBeNull();
    const topics = [...doc.querySelectorAll("article .page-meta__topics a")].map((a) => a.textContent).join(", ");
    expect(read(page, "index.md")).toContain(
      `\nBuilt with Claude (AI) · Automated checks · Run by Karthik\\\nData as of ${date?.[1]}.\\\n${topics}\n`,
    );
  });
});

describe('re-test: "Data as of" on the component fixture pages (coordinator\'s check)', () => {
  // content-style.md: "Data as of" is the latest retrieval date of the *page's* sources; PageMeta's own prop says "of
  // the sources the page cites". The renderer takes every source in sources.json (render.tsx:409). On the seven
  // pages sources.json holds only the page's sources (checked above), but a component fixture page renders with the
  // merged sources of every fixture bundle, so e.g. Waterfall/default cites one source retrieved 1 November 2024 and
  // reads "Data as of 28 November 2026". FP-10.
  it("FP-10 every component fixture page dates its data by the sources it lists", async () => {
    const { componentFixtures, componentFixtureData, renderComponentFixture } = await import(
      "../../src/renderer/fixtures/component-pages"
    );
    const sources = (componentFixtureData().sources as Sources).sources;
    const wrong: string[] = [];
    for (const { component, fixture } of componentFixtures) {
      const html = renderComponentFixture(component, fixture).files["index.html"] as string;
      const doc = new JSDOM(html).window.document;
      const shown = doc.querySelector("article .page-meta time")?.getAttribute("datetime");
      const listed = [...doc.querySelectorAll(".article__source-list > li")].map((li) => li.id.replace(/^source-/, ""));
      const latest =
        listed
          .map((id) => sources[id]?.retrieved_at.slice(0, 10))
          .sort()
          .at(-1) ?? null;
      if ((shown ?? null) !== latest) wrong.push(`${component}/${fixture}: shows ${shown}, its sources ${latest}`);
    }
    expect(wrong).toEqual([]);
    // Renders every component fixture page: past the 5 s default when the whole suite runs at once.
  }, 60_000);
});

describe("re-test: a percentage is never shown as money", () => {
  // content-style.md: a change is "5.0%" or "0.1 points"; a currency symbol belongs to a money figure. FP-8: Fixer
  // copies the first input's currency onto every derived value (cli/crates/news-fixer/src/page.rs:109), so once FP-3
  // gave the World Bank point "USD", major-report's percent change reads "rose by $5.0".
  function percentShownAsMoney(page: string): string[] {
    const data = json<PageData>(page, "data.json");
    const units = new Map<string, string>([
      ...Object.entries(data.points).map(([id, p]) => [id, p.unit] as [string, string]),
      ...Object.entries(data.derived).map(([id, d]) => [id, d.unit] as [string, string]),
    ]);
    const bad: string[] = [];
    const doc = dom(page);
    for (const el of doc.querySelectorAll("article [data-ref]")) {
      const unit = units.get(el.getAttribute("data-ref") ?? "");
      const text = ownText(el);
      // Table cells and axis labels may be bare (the unit is in the head); a derived change in a sentence never is.
      const change = (el.getAttribute("data-ref") ?? "").startsWith("dv_");
      if (unit === "Percent" && (/[$€£¥₹₩]/.test(text) || (change && !/\d%/.test(text)))) bad.push(`${text} (${unit})`);
      if (unit === "Percentage points" && (/[$€£¥₹₩%]/.test(text) || (change && !/\bpoints?\b/.test(text))))
        bad.push(`${text} (${unit})`);
    }
    // The description and index.md carry the same standfirst as plain text.
    for (const [id, d] of Object.entries(data.derived)) {
      if (d.unit === "Percent" && d.currency !== null) bad.push(`data.json ${id}: Percent with currency ${d.currency}`);
    }
    return bad;
  }
  it.each(PAGES.filter((p) => p !== "major-report"))("%s shows every percentage as a percentage", (page) => {
    expect(percentShownAsMoney(page)).toEqual([]);
  });
  it("FP-8 major-report shows its GDP change as 5.0%, not $5.0", () => {
    expect(percentShownAsMoney("major-report")).toEqual([]);
    expect(read("major-report", "index.md")).toContain("rose by 5.0% from 2024");
  });
});

describe("re-test: chart subtitles name one scale (FP-4 extended)", () => {
  const SCALES: [string, RegExp][] = [
    ["thousands", /\bthousands?\b|\bk\b/i],
    ["millions", /\bmillions?\b|\bmn?\b/i],
    ["billions", /\bbillions?\b|\bbn\b/i],
    ["trillions", /\btrillions?\b|\btrn\b/i],
  ];
  const subtitles = PAGES.flatMap((page) =>
    [...dom(page).querySelectorAll("article figure .figure-frame__subtitle")].map(
      (s) => [page, (s.textContent ?? "").trim()] as const,
    ),
  );
  it("there are chart and table subtitles to check", () => {
    expect(subtitles.length).toBeGreaterThanOrEqual(9);
  });
  // The known edge: a Copy subtitle "US$ bn" on values the chart shows in trillions would read "US$ bn, trillions".
  it.each(subtitles)("%s: %s names at most one scale", (_page, subtitle) => {
    expect(SCALES.filter(([, re]) => re.test(subtitle)).map(([s]) => s)).toHaveLength(
      SCALES.some(([, re]) => re.test(subtitle)) ? 1 : 0,
    );
  });
  it.each(PAGES)("%s: every chart value drawn bare and scaled away from its data names the scale", (page) => {
    const data = json<PageData>(page, "data.json");
    for (const figure of dom(page).querySelectorAll("article figure:has([data-island])")) {
      const subtitle = figure.querySelector(".figure-frame__subtitle")?.textContent ?? "";
      const props = JSON.parse(figure.querySelector("[data-island]")?.getAttribute("data-props") ?? "{}");
      const rows: { ref?: string; value?: string }[] = [
        ...(props.rows ?? []),
        ...(props.series ?? []).flatMap((s: { points?: { ref?: string; value?: string }[] }) => s.points ?? []),
      ];
      for (const row of rows) {
        if (!row.ref || !row.value || !data.points[row.ref] || /\d\s*(trn|bn|m|k)\b/.test(row.value)) continue;
        const shown = readFigure(row.value);
        const value = Math.abs(Number(data.points[row.ref].value));
        if (shown && Math.abs(shown.value - value) > shown.step) {
          expect(subtitle, `${page}: "${row.value}" for ${value}`).toMatch(/trillion|trn|billion|bn|million|thousand/);
        }
      }
    }
  });
});

// Re-test of fix round 3 (PR #117 after f713dd2), by a tester that built none of it. FP-10: "Data as of" dates only
// the sources the page cites (the ones its sources list shows) and is left out when it cites none. The merge with
// main: "Updated on" from the corrections work sits with FP-6's byline, "Data as of", topics and actions row.
describe("re-test 3: what the page cites dates it; Updated on joins the fixed base (FP-10, merge)", () => {
  type Inputs = Parameters<typeof import("../../src/renderer/render")["renderPage"]>[0];
  async function renderWith(page: string, change: (i: Inputs) => Inputs) {
    const { renderPage } = await import("../../src/renderer/render");
    const copy = json<{ copy: { fly_title: string; headline: string; summary: string } }>(page, "copy.json").copy;
    const inputs: Inputs = {
      oui: read(page, "page.oui"),
      data: json(page, "data.json"),
      sources: json(page, "sources.json"),
      head: { flyTitle: copy.fly_title, headline: copy.headline, summary: copy.summary },
      categories: json<{ categories: string[] }>(page, "page.json").categories,
    };
    const { files } = renderPage(change(inputs));
    return {
      doc: new JSDOM(files["index.html"] as string).window.document,
      md: files["index.md"] as string,
    };
  }
  // index.md's meta lines end in a Markdown hard break: a backslash, then the newline.
  const BR = "\\\n";
  const BYLINE = "Built with Claude (AI) · Automated checks · Run by Karthik";
  const shownDate = (doc: Document) => doc.querySelector("article .page-meta time:not(.page-meta__updated time)");

  it.each(PAGES)(
    "%s: a later source in sources.json that the page does not cite leaves the date alone",
    async (page) => {
      const before = shownDate(dom(page))?.getAttribute("datetime");
      const { doc, md } = await renderWith(page, (i) => {
        const sources = structuredClone(i.sources) as Sources;
        const any = Object.values(sources.sources)[0];
        sources.sources.src_tester_uncited = { ...any, title: "Uncited", retrieved_at: "2026-12-31T09:00:00Z" };
        return { ...i, sources };
      });
      expect(before).toMatch(/^\d{4}-\d{2}-\d{2}$/);
      expect(shownDate(doc)?.getAttribute("datetime")).toBe(before);
      expect(doc.querySelector("#source-src_tester_uncited")).toBeNull();
      expect(md).not.toContain("31 December 2026");
    },
  );

  it("a page that cites no source has no data line in HTML or Markdown, and no stray empty line", async () => {
    const { doc, md } = await renderWith("news-story", (i) => ({
      ...i,
      oui: 'root = Page([facts])\nfacts = Prose(["A page that cites nothing."])',
      head: { ...i.head, summary: "A standfirst without a figure." },
    }));
    const meta = doc.querySelector("article .article__head .page-meta");
    expect(doc.querySelectorAll(".article__source-list > li")).toHaveLength(0);
    expect(meta?.querySelector("time")).toBeNull();
    expect(meta?.textContent).not.toMatch(/Data as of|Data date/);
    // Byline, then the topics: two lines, none empty.
    const lines = [...(meta?.children ?? [])];
    expect(lines.map((l) => l.tagName)).toEqual(["P", "UL"]);
    for (const l of lines) expect(l.textContent?.trim()).not.toBe("");
    expect(md).toContain(`\n${BYLINE}${BR}Monetary policy\n`);
    expect(md).not.toMatch(/Data as of|Data date/);
    expect(md).not.toContain(`${BR}${BR}`);
    expect(md).not.toContain(`${BR}\n`);
  });

  it.each(PAGES)(
    "%s: a revised page shows Updated on as a fourth line, in order, beside the actions row",
    async (page) => {
      const plain = dom(page);
      expect(plain.querySelector(".page-meta__updated")).toBeNull();
      expect(read(page, "index.md")).not.toContain("Updated on");
      const { doc, md } = await renderWith(page, (i) => ({ ...i, head: { ...i.head, updatedOn: "2026-12-03" } }));
      const meta = doc.querySelector("article .article__head .page-meta");
      expect([...(meta?.children ?? [])].map((c) => c.className)).toEqual([
        "page-meta__line",
        "page-meta__line",
        "page-meta__line page-meta__topics",
        "page-meta__line page-meta__updated",
      ]);
      const updated = meta?.querySelector(".page-meta__updated");
      expect(updated?.textContent).toBe("Updated on 3 December 2026");
      expect(updated?.querySelector("time")?.getAttribute("datetime")).toBe("2026-12-03");
      // No change note in a rendered page's sources panel yet, so plain text, not a link to a missing anchor.
      expect(updated?.querySelector("a")).toBeNull();
      // The rest of the fixed base is unchanged by the update.
      expect(shownDate(doc)?.getAttribute("datetime")).toBe(shownDate(plain)?.getAttribute("datetime"));
      expect(doc.querySelectorAll("article .sources-panel__actions a")).toHaveLength(4);
      const date = /Data as of (\d{1,2} [A-Z][a-z]+ \d{4})/.exec(meta?.textContent ?? "")?.[1];
      const topics = [...doc.querySelectorAll("article .page-meta__topics a")].map((a) => a.textContent).join(", ");
      expect(md).toContain(`\n${BYLINE}${BR}Data as of ${date}.${BR}${topics}${BR}Updated on 3 December 2026\n`);
    },
  );

  it("FP-8 major-report: the derived change is a bare percentage everywhere, in data.json, HTML, meta and Markdown", () => {
    const data = json<{ derived: Record<string, { unit: string; currency: string | null; scale: string | null }> }>(
      "major-report",
      "data.json",
    );
    const ratios = Object.values(data.derived).filter((d) => ["Percent", "Percentage points"].includes(d.unit));
    expect(ratios.length).toBeGreaterThan(0);
    for (const d of ratios) expect([d.currency, d.scale]).toEqual([null, null]);
    const html = read("major-report", "index.html");
    expect(html).not.toMatch(/\$5\.0(?!\d)/);
    expect(dom("major-report").querySelector('meta[name="description"]')?.getAttribute("content")).toContain(
      "rose by 5.0% from 2024",
    );
    expect(read("major-report", "index.md")).toContain("up 5.0% on 2024");
  });

  it("FP-8 every page: no Percent or Percentage-points derived value carries a currency or a scale", () => {
    for (const page of PAGES) {
      const data = json<{ derived: Record<string, { unit: string; currency: string | null; scale?: string | null }> }>(
        page,
        "data.json",
      );
      for (const [id, d] of Object.entries(data.derived)) {
        if (["Percent", "Percentage points"].includes(d.unit))
          expect([d.currency, d.scale ?? null], `${page} ${id}`).toEqual([null, null]);
      }
    }
  });

  it("FP-7 science: one topic, Science, linking /science; no page links a hub outside the seed", () => {
    expect(json<{ categories: string[] }>("science", "page.json").categories).toEqual(["science"]);
    const links = [...dom("science").querySelectorAll("article .page-meta__topics a")];
    expect(links.map((a) => [a.textContent, a.getAttribute("href")])).toEqual([["Science", "/science"]]);
    expect(read("science", "index.md")).toContain(`Data as of 18 November 2026.${BR}Science\n`);
  });
});
