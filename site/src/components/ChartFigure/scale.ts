// Chart geometry: the value axis (4 to 6 gridlines on round numbers, bars from zero) and the bare numbers that
// label ticks and marks (design/charts.md, "Axes and scales"). Geometry uses Number() of the exact decimal, never
// for text: every label is written from the decimal string through the shared formatters, so no float noise
// ever reaches the page. Nothing here converts a value: a scale change (millions shown as bn) moves the point.
import { compactNumber, formatNumber, SCALE_EXPONENT, type Scale, unitKind } from "../../format";
import { decimalToString, magnitude, parseDecimal, shiftDecimal } from "../../format/decimal";

export interface Measure {
  unit: string;
  currency: string | null;
  scale: Scale | null;
}

export interface Tick {
  /** The tick's value in the source's own scale, as an exact decimal. */
  value: string;
  /** Position from the top of the plot, 0-100. */
  y: number;
  /** The bare number shown on the axis ("400", "2.5", "−1,000"); the top percentage tick carries "%". */
  label: string;
  /** True for the zero line (bars) or the bottom of the axis (lines): drawn as the baseline. */
  baseline: boolean;
}

export interface ValueScale {
  min: number;
  max: number;
  ticks: Tick[];
  /** Position from the top of the plot (0-100) of a value in the source's scale. */
  y: (value: number) => number;
  /** Position of zero, clamped to the plot; the bars' baseline. */
  zero: number;
  /** The power of ten the axis and bare labels are written in (9 for bn); 0 for percentages. */
  displayExponent: number;
}

const MANTISSAS = [1, 2, 5] as const;

/** The step decimal: mantissa × 10^exp, exactly. */
export function stepDecimal(k: number, mantissa: number, exp: number): string {
  return decimalToString(shiftDecimal(parseDecimal(String(k * mantissa)), exp));
}

/**
 * A round-number axis over the values: steps of 1, 2 or 5 × 10^n, 4 to 6 gridlines where the data allows.
 * `includeZero` (bars, columns, and lines by default) stretches the axis to zero.
 */
export function niceScale(
  values: readonly number[],
  measure: Measure,
  { includeZero = true, displayExponent }: { includeZero?: boolean; displayExponent?: number } = {},
): ValueScale {
  const finite = values.filter((v) => Number.isFinite(v));
  let lo = finite.length ? Math.min(...finite) : 0;
  let hi = finite.length ? Math.max(...finite) : 1;
  if (includeZero) {
    lo = Math.min(lo, 0);
    hi = Math.max(hi, 0);
  }
  if (lo === hi) {
    // One value (or all equal): give it room above and, unless it sits on zero, below.
    const pad = Math.abs(hi) || 1;
    if (hi > 0 || !includeZero) hi += pad / 2;
    if (lo < 0 || !includeZero) lo -= pad / 2;
    if (lo === hi) hi = lo + 1;
  }
  const span = hi - lo;
  const base = Math.floor(Math.log10(span)) - 1;
  let chosen: { k0: number; k1: number; mantissa: number; exp: number } | null = null;
  outer: for (let exp = base; exp <= base + 2; exp++) {
    for (const mantissa of MANTISSAS) {
      const step = mantissa * 10 ** exp;
      const k0 = Math.floor(lo / step + 1e-9);
      const k1 = Math.ceil(hi / step - 1e-9);
      if (k1 - k0 + 1 <= 6) {
        chosen = { k0, k1, mantissa, exp };
        break outer;
      }
    }
  }
  const { k0, k1, mantissa, exp } = chosen ?? { k0: 0, k1: 1, mantissa: 1, exp: Math.ceil(Math.log10(span)) };
  const step = mantissa * 10 ** exp;
  const min = k0 * step;
  const max = k1 * step;
  const y = (v: number) => ((max - v) / (max - min)) * 100;
  const kind = unitKind(measure.unit);
  const display = displayExponent ?? 0;
  const sourceExp = SCALE_EXPONENT[measure.scale ?? "units"];
  // Digits after the point the step needs once written in the display unit.
  const places = Math.max(0, -(exp + sourceExp - display));
  const ticks: Tick[] = [];
  for (let k = k0; k <= k1; k++) {
    const value = stepDecimal(k, mantissa, exp);
    const shown = decimalToString(shiftDecimal(parseDecimal(value), sourceExp - display));
    let label = formatNumber(shown, { decimals: places, sourceDecimals: places });
    if (k === k1 && kind === "percent") label = `${label}%`;
    // Bars and columns: the zero line (always on the axis, since it includes zero). Lines: the axis bottom.
    ticks.push({ value, y: y(k * step), label, baseline: includeZero ? k === 0 : k === k0 });
  }
  return { min, max, ticks, y, zero: Math.min(100, Math.max(0, y(0))), displayExponent: display };
}

/** The decimal with the largest magnitude, as written ("−3132.5" beats "1695.2"). */
export function largestMagnitude(values: readonly string[]): string | null {
  let best: string | null = null;
  let bestMag = Number.NEGATIVE_INFINITY;
  for (const v of values) {
    const p = parseDecimal(v);
    const m = magnitude(p);
    if (best === null || m > bestMag || (m === bestMag && Math.abs(Number(v)) > Math.abs(Number(best)))) {
      best = v;
      bestMag = m;
    }
  }
  return best;
}

/**
 * The power of ten bare labels are written in: what the compact form of the largest value uses (9 for "$391.0bn",
 * so the axis reads 100, 200 … 400). Percentages, points and basis points are written as they are.
 */
export function displayExponent(values: readonly string[], measure: Measure): number {
  const kind = unitKind(measure.unit);
  if (kind !== "other" && !measure.currency) return 0;
  const big = largestMagnitude(values);
  if (big === null) return 0;
  return compactNumber(big, { scale: measure.scale ?? "units" }).exponent;
}

/**
 * The subtitle with the scale bare labels are written in ("…, trillions" when 30.8trn shows as "30.8"), so the chart
 * states it by code (content-style.md: the unit appears once, in the subtitle). Unchanged for exponent 0.
 * Only the unit's own scale word is ever replaced, in the same form ("US$ m" → "US$ trn", "Millions of US$" →
 * "Billions of US$"): an abbreviation right after a currency ("US$ m", "€bn", "KES m"), else the subtitle's only
 * long scale word ("million m²"). Anything else is the writer's ("10-K", "M&A", "Thousand Oaks", a bare "m" that
 * may be metres): it is left alone and the scale is appended, so the subtitle and the labels always agree.
 */
export function withScale(subtitle: string, exponent: number): string {
  const scale = (Object.keys(SCALE_EXPONENT) as Scale[]).find((s) => s !== "units" && SCALE_EXPONENT[s] === exponent);
  if (!scale) return subtitle;
  const unit = unitScaleWord(subtitle);
  if (unit) {
    const named = scaleWord(unit.word) as NonNullable<ReturnType<typeof scaleWord>>;
    if (named.scale === scale) return subtitle;
    const end = unit.index + unit.word.length;
    return `${subtitle.slice(0, unit.index)}${replacement(unit.word, named, scale)}${subtitle.slice(end)}`;
  }
  // No unit word to replace: a scale already named anywhere (a bare "bn", one of two long words) is left as written.
  const words = [...subtitle.matchAll(LONG_WORD), ...subtitle.matchAll(BARE_ABBREVIATION)];
  return words.some((m) => scaleWord(m[0])?.scale === scale) ? subtitle : `${subtitle}, ${scale}`;
}

/** A currency (US$, $, €, £, ¥, ₹, ₩ or a three-letter code) and the word right after it ("US$ m", "€bn"). */
const CURRENCY_WORD = /(?:\b[A-Z]{3}(?![A-Za-z])|(?:\b[A-Z]{1,2})?\$|[€£¥₹₩])\s?([A-Za-z]+)(?![\w&²³-])/g;
/** A long scale word, whole ("Millionth" and "Billionaires" are not). */
const LONG_WORD = /\b(?:thousand|million|billion|trillion)s?\b/gi;
/** A lower-case abbreviation standing alone (not "km", "10-K", "M&A", "m²"). */
const BARE_ABBREVIATION = /(?<![\w&-])(?:k|mn?|bn|trn)(?![\w&²³-])/g;

/** The unit's scale word and where it starts, or null when there is none or it is ambiguous. */
function unitScaleWord(subtitle: string): { index: number; word: string } | null {
  for (const m of subtitle.matchAll(CURRENCY_WORD)) {
    const word = m[1] as string;
    if (scaleWord(word)) return { index: (m.index ?? 0) + m[0].length - word.length, word };
  }
  const long = [...subtitle.matchAll(LONG_WORD)];
  // shortcut: a lone long word is taken as the unit's ("a thousand staff" with no currency would be replaced too);
  // tie it to "of <unit>" or the unit position if a real subtitle shows that.
  return long.length === 1 ? { index: long[0]?.index ?? 0, word: long[0]?.[0] as string } : null;
}

const ABBREVIATION_SCALE: Record<string, Scale> = {
  k: "thousands",
  m: "millions",
  mn: "millions",
  bn: "billions",
  trn: "trillions",
};

/** The scale a word names, and whether it is the long form (with its plural "s"). */
function scaleWord(word: string): { scale: Scale; long: boolean; plural: string } | null {
  const w = word.toLowerCase();
  const abbreviated = ABBREVIATION_SCALE[w];
  if (abbreviated) return { scale: abbreviated, long: false, plural: "" };
  const m = /^(thousand|million|billion|trillion)(s?)$/.exec(w);
  return m ? { scale: `${m[1]}s` as Scale, long: true, plural: m[2] as string } : null;
}

/** The shown scale in the replaced word's form: an abbreviation in lower case, a long word in its case pattern. */
function replacement(word: string, named: { long: boolean; plural: string }, scale: Scale): string {
  if (!named.long) return SCALE_ABBREVIATION[scale];
  const text = `${scale.slice(0, -1)}${named.plural}`;
  if (word === word.toUpperCase()) return text.toUpperCase();
  return word[0] === word[0]?.toUpperCase() ? `${text[0]?.toUpperCase()}${text.slice(1)}` : text;
}

/** content-style.md, "Numbers": m, bn, trn; thousands has no abbreviation. */
const SCALE_ABBREVIATION: Record<Scale, string> = {
  units: "",
  thousands: "thousands",
  millions: "m",
  billions: "bn",
  trillions: "trn",
};

/** withScale for a chart of series on one axis: the exponent of all their values, in the first series' measure. */
export function seriesSubtitle(
  subtitle: string,
  series: readonly (Measure & { points: readonly { value: string | null }[] })[],
): string {
  const first = series[0];
  if (!first) return subtitle;
  const values = series.flatMap((s) => s.points.flatMap((p) => (p.value === null ? [] : [p.value])));
  return withScale(subtitle, displayExponent(values, first));
}

/**
 * A value as a bare number in the axis's display unit, for value labels next to marks: "391.0" (bn), "2.4" (%),
 * "4.50" (a rate). One decimal place for m/bn/trn; everything else keeps the digits the source published.
 */
export function bareNumber(value: string, measure: Measure, exponent: number): string {
  const sourceExp = SCALE_EXPONENT[measure.scale ?? "units"];
  const shifted = shiftDecimal(parseDecimal(value), sourceExp - exponent);
  const available = shifted.frac.length;
  const places = exponent > 0 ? Math.min(1, available) : available;
  return formatNumber(decimalToString(shifted), { decimals: places, sourceDecimals: available });
}

/**
 * A tight plot (narrower than 20em of its own text, ChartFigure.css) is laid out for 16 characters, its labels
 * wrapping to their room.
 */
const TIGHT_CHARS = 16;
/**
 * The narrowest plot that shows each label set, in em of its label text: phone labels from 20em (narrower is
 * tight), wide labels from 40em. In em, so the same at any text size; only the px gaps beside the axis are not.
 */
const PLOT_EM = { phone: 20, wide: 40 } as const;
/**
 * The narrowest tight plot, in em of its text: a 300-320px phone at 200% text. Tight labels are thinned until their
 * words fit there, so they wrap only between words; narrower still, a word may break rather than meet a neighbour.
 */
const TIGHT_PLOT_EM = 10;
/**
 * Plot widths in em (ChartFigure.css, `is-last-from-*`) from which a phone axis whose set is just its first label
 * also shows its last: the set is picked for a 20em plot, but most phones draw a wider one (FP-19).
 */
export const LAST_FROM_EM = [22, 24, 26, 28, 30, 32, 34, 36, 38] as const;
/** 1ch of the label text: a Fira Sans figure, in em. Value-axis and end-label widths are given in ch. */
const CH_EM = 0.56;
/** The label text in px at 100% text (--font-size-label) and the px gaps beside the x axis (ChartFigure.css). */
const LABEL_PX = 13.5;
const AXIS_GAP_PX = 8; // --space-3, after the value axis's labels (--chart-axis-inset)
const END_GAP_PX = 12; // --space-4, before a line chart's end labels (--chart-end-room)
/** The least room between two x labels, in em (under 3px at 100% text). */
const LABEL_GAP_EM = 0.2;

/** Fira Sans regular advance widths in em (measured, tabular figures), by character; anything else counts 1em. */
const GLYPH_EM: Record<string, number> = Object.fromEntries(
  (
    [
      ["0123456789−$€£CV", 0.56],
      [" ", 0.27],
      ["A", 0.57],
      ["BR", 0.61],
      ["D", 0.64],
      ["EXa", 0.54],
      ["Fvxy", 0.49],
      ["G", 0.63],
      ["HN", 0.68],
      ["I", 0.3],
      ["J", 0.31],
      ["Kbhnp", 0.59],
      ["L", 0.5],
      ["M", 0.78],
      ["OQ", 0.69],
      ["Pou", 0.58],
      ["SYe", 0.55],
      ["TZg–/", 0.52],
      ["U", 0.66],
      ["W", 0.83],
      ["c", 0.48],
      ["dq", 0.6],
      ["f", 0.34],
      ["ij", 0.28],
      ["k", 0.51],
      ["l", 0.29],
      ["m", 0.86],
      ["r", 0.39],
      ["s", 0.47],
      ["t", 0.36],
      ["w", 0.72],
      ["z", 0.44],
      [".,:;", 0.24],
      ["'’", 0.23],
      ["-", 0.4],
      ["%", 0.9],
      ["()", 0.32],
      ["&", 0.73],
    ] as const
  ).flatMap(([chars, em]) => [...chars].map((c) => [c, em])),
);

/** How wide an x label is, in em of its text. */
export function labelEm(label: string): number {
  return [...label].reduce((sum, c) => sum + (GLYPH_EM[c] ?? 1), 0);
}

/** Room the plot gives up beside its x axis, in ch: its value axis (or a heatmap's row names) and end labels. */
export interface XAxisRoom {
  /** The value axis's labels, as `axisChars` measures them (a heatmap: its longest row name). */
  axis: number;
  /** A line chart's end-label column on screens under 600px and from 600px (LineChart.css), when it has one. */
  end?: { phone: number; wide: number };
}

/**
 * The narrowest x axis that shows each label set, in em. Phone labels: a 20em plot at 100% text on a phone, with
 * the phone end column; or, from a 600px screen, at about 200% text (a plot that narrow needs it), with the wide
 * column but px gaps half as wide in em. Wide labels: a 40em plot at 100% text with the wide column.
 */
export function narrowestAxisEm(
  room: XAxisRoom,
  phonePlot: number = PLOT_EM.phone,
): { phone: number; wide: number; tight: number } {
  const axis = (end: number, text: number) =>
    (room.axis + end) * CH_EM + (AXIS_GAP_PX + (room.end ? END_GAP_PX : 0)) / (LABEL_PX * text);
  const phone = room.end
    ? Math.min(phonePlot - axis(room.end.phone, 1), phonePlot - axis(room.end.wide, 2))
    : phonePlot - axis(0, 1);
  // A tight plot moves its end labels below, so only the value axis (or row names) takes room, at 200% text.
  const tight = TIGHT_PLOT_EM - room.axis * CH_EM - AXIS_GAP_PX / (LABEL_PX * 2);
  return { phone, wide: PLOT_EM.wide - axis(room.end?.wide ?? 0, 1), tight };
}

/** Stops 0, step, 2·step … and the last, dropping one less than a full step before the last (pinned to the edge). */
function strideStops(count: number, step: number): Set<number> {
  const shown = new Set<number>();
  if (count === 0) return shown;
  for (let i = 0; i < count; i += step) shown.add(i);
  const last = count - 1;
  for (const i of [...shown]) if (i !== 0 && i !== last && last - i < step) shown.delete(i);
  shown.add(last);
  return shown;
}

/**
 * Whether the labels at `shown` clear each other on an axis `width` em wide, where they really sit: the first may
 * be pinned to run right from its stop and the last left from its (plot.tsx), the rest are centred on theirs.
 */
function labelsClear(labels: readonly string[], xs: readonly number[], shown: Set<number>, width: number): boolean {
  const order = [...shown].sort((a, b) => a - b);
  let end = Number.NEGATIVE_INFINITY;
  return order.every((i, k) => {
    const w = labelEm(labels[i] ?? "");
    const x = ((xs[i] ?? 0) / 100) * width;
    const [from, to] = k === 0 ? [x, x + w] : k === order.length - 1 ? [x - w, x] : [x - w / 2, x + w / 2];
    const clear = k === 0 || from >= end + LABEL_GAP_EM;
    end = to;
    return clear;
  });
}

/**
 * The stops to label on an axis `width` em wide: evenly thinned (first, last and every step between), as many as
 * fit with 2ch around each, then fewer until they clear each other where they sit; just the first when not even
 * the last fits beside it.
 */
function fittingStops(labels: readonly string[], xs: readonly number[], width: number): Set<number> {
  const count = labels.length;
  const longest = Math.max(CH_EM, ...labels.map(labelEm));
  const fits = Math.max(2, Math.floor(width / (longest + 2 * CH_EM)));
  for (let step = Math.max(1, Math.ceil((count - 1) / (fits - 1))); step < Math.max(2, count); step++) {
    const shown = strideStops(count, step);
    if (labelsClear(labels, xs, shown, width)) return shown;
  }
  return new Set(count ? [0] : []);
}

/**
 * X labels for a plot: every label that fits, thinned evenly on phones rather than rotated (design/charts.md,
 * "Axes and scales"), checked where each label sits on the narrowest axis that shows it, so no two ever meet
 * (FP-18). `xs` are the stops' positions, 0-100; `room` is what the plot gives up beside the axis.
 */
export function xLabelPlan(
  labels: readonly string[],
  xs: readonly number[],
  room: XAxisRoom,
): {
  x: number;
  label: string;
  phone: boolean;
  wide: boolean;
  tight: boolean;
  room: number;
  lastFrom: number | null;
}[] {
  const width = narrowestAxisEm(room);
  const phone = fittingStops(labels, xs, width.phone);
  const wide = fittingStops(labels, xs, width.wide);
  const tight = tightLabels(labels, xs, width.tight);
  const last = labels.length - 1;
  // FP-19: a phone set of just the first label still shows the last from the plot width where both clear each other.
  const ends = new Set([0, last]);
  const lastFrom =
    last > 0 && phone.size === 1
      ? (LAST_FROM_EM.find((em) => labelsClear(labels, xs, ends, narrowestAxisEm(room, em).phone)) ?? null)
      : null;
  return labels.map((label, i) => ({
    x: xs[i] ?? 0,
    label,
    phone: phone.has(i),
    wide: wide.has(i),
    tight: tight.has(i),
    room: tight.get(i) ?? 0,
    lastFrom: i === last ? lastFrom : null,
  }));
}

/** The widest word of a label, in em: a tight label wraps only between words, so each must fit its room. */
const widestWordEm = (label: string) => Math.max(0, ...label.split(/\s+/).map(labelEm));

/**
 * The labels a tight plot keeps (first, last and evenly between, for TIGHT_CHARS characters, thinned further until
 * every word fits its room on an axis `axisEm` wide), each with the widest it may wrap to, as a % of the x axis: half
 * the way to its neighbours, so no two ever touch. A tight plot moves its end labels below, so it gives up no room
 * to them. The first and last are always kept (FP-20).
 */
export function tightLabels(
  labels: readonly string[],
  xs: readonly number[],
  axisEm: number = Number.POSITIVE_INFINITY,
): Map<number, number> {
  const count = labels.length;
  const longest = Math.max(1, ...labels.map((l) => l.length));
  const most = Math.max(2, Math.floor(TIGHT_CHARS / (longest + 2)));
  for (let step = Math.max(1, Math.ceil((count - 1) / (most - 1))); ; step++) {
    const rooms = tightRooms(
      xs,
      [...strideStops(count, step)].sort((a, b) => a - b),
    );
    const fit = [...rooms].every(([i, room]) => widestWordEm(labels[i] ?? "") <= (room / 100) * axisEm);
    if (fit || step >= count - 1) return rooms;
  }
}

/** Each shown stop's room, as a % of the axis. */
function tightRooms(xs: readonly number[], shown: readonly number[]): Map<number, number> {
  const rooms = new Map<number, number>();
  const GAP = 2; // % of the axis between neighbouring labels
  shown.forEach((i, k) => {
    const x = xs[i] ?? 0;
    const before = k > 0 ? x - (xs[shown[k - 1] as number] ?? 0) : null;
    const after = k < shown.length - 1 ? (xs[shown[k + 1] as number] ?? 100) - x : null;
    let room: number;
    if (before === null && after === null) room = 100;
    else if (before === null)
      room = (after as number) / 2; // the first label runs right from its stop
    else if (after === null)
      room = before / 2; // the last runs left from its stop
    else room = Math.min(before, after); // a middle label is centred on its stop
    rooms.set(i, Math.max(0, Math.round((room - GAP) * 10) / 10));
  });
  return rooms;
}

/** The width of the axis labels, in ch. */
export function axisChars(ticks: readonly { label: string }[]): number {
  return Math.max(2, ...ticks.map((t) => t.label.length));
}

/** The width of the axis labels, in ch, so marks start after them. */
export function axisWidth(ticks: readonly { label: string }[]): string {
  return `${axisChars(ticks)}ch`;
}
