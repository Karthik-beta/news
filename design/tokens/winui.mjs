// Generates NewsTokens.g.xaml (a WinUI ResourceDictionary for Board) from tokens.json and winui.json.
// Plan and rules: design/board.md, "Token generation". Called by build.mjs; the test is
// scripts/tests/winui-tokens.test.ts. Throws, with the offending name, on any reference that does not resolve.

// Fluent keys that do not exist in Windows App SDK 2.7.0 (board spike, 1 Dec 2026). winui.json must not name them.
// shortcut: the Brush variants are dropped with the Color, which is the only one the spike probed; confirm if needed.
export const ABSENT_IN_WINAPPSDK = [
  "SystemFillColorAttention",
  "SystemFillColorAttentionBrush",
  "SystemFillColorAttentionBackgroundBrush",
];

const HEX = /^#[0-9A-Fa-f]{6}$/;
const pascal = (path) =>
  path
    .flatMap((p) => String(p).split("-"))
    .map((w) => w[0].toUpperCase() + w.slice(1))
    .join("");
const argb = (hex) => `#FF${hex.slice(1).toUpperCase()}`;

function lookup(tokens, dotted, what) {
  let node = tokens;
  for (const k of dotted.split(".")) {
    node = node?.[k];
    if (node === undefined) throw new Error(`${what}: no token "${dotted}" in tokens.json`);
  }
  if (!("$value" in node)) throw new Error(`${what}: "${dotted}" is a group, not a token`);
  return node;
}

/** A dimension token in px (rem is 16 px); null for ch, which is not a screen size. */
function px(tok, what) {
  const { value, unit } = tok.$value;
  if (unit === "ch") return null;
  if (unit === "rem") return value * 16;
  if (unit === "px") return value;
  throw new Error(`${what}: unit "${unit}" is not a screen size`);
}

/** Every leaf under tokens[group], as [path, token]. */
function leaves(node, path, out = []) {
  for (const [k, v] of Object.entries(node)) {
    if (k.startsWith("$") || typeof v !== "object" || v === null) continue;
    if ("$value" in v) out.push([[...path, k], v]);
    else leaves(v, [...path, k], out);
  }
  return out;
}

export function generateXaml(tokens, winui) {
  const colors = [];
  for (const group of ["color", "chart"])
    for (const [path, tok] of leaves(tokens[group], [group])) {
      if ((tok.$type ?? tokens[group].$type) !== "color") continue;
      const light = tok.$value;
      const dark = tok.$extensions?.["news.dark"] ?? light;
      for (const v of [light, dark]) if (!HEX.test(v)) throw new Error(`${path.join(".")}: "${v}" is not #RRGGBB`);
      colors.push({ dotted: path.join("."), name: `News${pascal(path.filter((p) => p !== "color"))}`, light, dark });
    }
  const byDotted = new Map(colors.map((c) => [c.dotted, c]));
  const colorOf = (dotted, what) => {
    const c = byDotted.get(dotted);
    if (!c) throw new Error(`${what}: "${dotted}" is not a colour token`);
    return c;
  };

  const faces = Object.entries(winui.faces);
  const faceKey = (id) => `NewsFont${pascal([id])}`;
  const faceOf = (ref, what) => {
    const id = ref.replace(/^faces\./, "");
    if (!winui.faces[id]) throw new Error(`${what}: no face "${id}" in winui.json`);
    return faceKey(id);
  };

  // Fluent overrides, resolved to [key, kind, value] before anything is written, so every error surfaces.
  const fluentColour = []; // per-theme: [key, "Color" | "Brush", News colour or "transparent"]
  const fluentOther = []; // top level, as finished XAML lines
  for (const [key, ref] of Object.entries(winui.fluent)) {
    const what = `winui.json fluent.${key}`;
    if (ABSENT_IN_WINAPPSDK.includes(key))
      throw new Error(`${what}: "${key}" does not exist in Windows App SDK 2.7.0; remove it from winui.json`);
    if (key.endsWith("CornerRadius")) {
      const r = px(lookup(tokens, ref, what), what);
      fluentOther.push(`<CornerRadius x:Key="${key}">${r}</CornerRadius>`);
    } else if (key.endsWith("FontFamily")) {
      fluentOther.push(`<StaticResource x:Key="${key}" ResourceKey="${faceOf(ref, what)}"/>`);
    } else {
      const kind = /Color(Light|Dark)?\d?$/.test(key) ? "Color" : "Brush";
      fluentColour.push([key, kind, ref === "transparent" ? ref : colorOf(ref, what)]);
    }
  }

  const sizeGroups = ["font.size", "space", "border", "layout", "board"];
  const sizes = sizeGroups.flatMap((g) =>
    leaves(
      g.split(".").reduce((n, k) => n[k], tokens),
      g.split("."),
    ).flatMap(([path, tok]) => {
      const v = px(tok, path.join("."));
      return v === null ? [] : [{ path, v }];
    }),
  );

  const o = [];
  const add = (indent, line) => o.push(`${"  ".repeat(indent)}${line}`);
  o.push("<!-- GENERATED from tokens.json and winui.json by build.mjs. Do not edit by hand. -->");
  o.push(
    '<ResourceDictionary xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">',
  );

  add(1, "<ResourceDictionary.ThemeDictionaries>");
  for (const theme of ["Light", "Dark", "HighContrast"]) {
    add(2, `<ResourceDictionary x:Key="${theme}">`);
    for (const c of colors) {
      if (theme === "HighContrast") {
        const sys = winui.highContrast[c.dotted] ?? "SystemColorWindowTextColor";
        add(3, `<SolidColorBrush x:Key="${c.name}Brush" Color="{ThemeResource ${sys}}"/>`);
      } else {
        add(3, `<Color x:Key="${c.name}Color">${argb(theme === "Dark" ? c.dark : c.light)}</Color>`);
        add(3, `<SolidColorBrush x:Key="${c.name}Brush" Color="{StaticResource ${c.name}Color}"/>`);
      }
    }
    if (theme !== "HighContrast")
      for (const [key, kind, c] of fluentColour) {
        if (kind === "Color")
          if (c === "transparent") add(3, `<Color x:Key="${key}">#00000000</Color>`);
          else add(3, `<StaticResource x:Key="${key}" ResourceKey="${c.name}Color"/>`);
        else if (c === "transparent") add(3, `<SolidColorBrush x:Key="${key}" Color="Transparent"/>`);
        else add(3, `<SolidColorBrush x:Key="${key}" Color="{StaticResource ${c.name}Color}"/>`);
      }
    add(2, "</ResourceDictionary>");
  }
  add(1, "</ResourceDictionary.ThemeDictionaries>");

  for (const { path, v } of sizes) add(1, `<x:Double x:Key="News${pascal(path)}">${v}</x:Double>`);
  for (const [name, tok] of Object.entries(tokens.border)) {
    if (name.startsWith("$")) continue;
    add(1, `<Thickness x:Key="NewsBorder${pascal([name])}Thickness">${px(tok, `border.${name}`)}</Thickness>`);
  }
  for (const [name, tok] of Object.entries(tokens.radius)) {
    if (name.startsWith("$")) continue;
    const r = px(tok, `radius.${name}`);
    add(1, `<CornerRadius x:Key="NewsRadius${pascal([name])}">${r}</CornerRadius>`);
    add(1, `<x:Double x:Key="NewsRadius${pascal([name])}Value">${r}</x:Double>`);
  }
  for (const [name, tok] of Object.entries(tokens.motion)) {
    if (name.startsWith("$")) continue;
    const ms = tok.$value.value;
    add(1, `<x:Double x:Key="NewsMotion${pascal([name])}Ms">${ms}</x:Double>`);
    add(1, `<x:String x:Key="NewsMotion${pascal([name])}">0:0:${(ms / 1000).toFixed(3)}</x:String>`);
  }

  for (const [id, f] of faces)
    add(1, `<FontFamily x:Key="${faceKey(id)}">ms-appx:///Assets/Fonts/${f.file}#${f.family}</FontFamily>`);
  for (const line of fluentOther) add(1, line);

  for (const [key, s] of Object.entries(winui.styles)) {
    const what = `winui.json styles.${key}`;
    const size = lookup(tokens, s.size, what);
    const lh = lookup(tokens, s.lineHeight, what).$value;
    if (typeof lh !== "number") throw new Error(`${what}: "${s.lineHeight}" is not a number token`);
    const sizeKey = `News${pascal(s.size.split("."))}`;
    add(1, `<Style x:Key="${key}" TargetType="TextBlock">`);
    add(2, `<Setter Property="FontFamily" Value="{StaticResource ${faceOf(`faces.${s.face}`, what)}}"/>`);
    add(2, `<Setter Property="FontSize" Value="{StaticResource ${sizeKey}}"/>`);
    add(2, `<Setter Property="LineHeight" Value="${Math.round(px(size, what) * lh)}"/>`);
    add(2, `<Setter Property="LineStackingStrategy" Value="BlockLineHeight"/>`);
    if (s.foreground)
      add(2, `<Setter Property="Foreground" Value="{ThemeResource ${colorOf(s.foreground, what).name}Brush}"/>`);
    add(1, "</Style>");
  }

  for (const k of Object.keys(winui.highContrast)) colorOf(k, "winui.json highContrast");
  o.push("</ResourceDictionary>");
  return `${o.join("\n")}\n`;
}
