// Board's WinUI resources are generated from tokens.json and winui.json (design/board.md, "Token generation").
// These tests are the drift check: the committed NewsTokens.g.xaml must equal a fresh generation, and every
// reference in winui.json must resolve. CI also runs `bun run tokens` and `git diff --exit-code` on the file.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
// @ts-expect-error: plain ESM with no type declarations
import { ABSENT_IN_WINAPPSDK, generateXaml } from "../../design/tokens/winui.mjs";
import { root } from "../lib";

const read = (p: string) => readFileSync(join(root, p), "utf8");
const tokens = JSON.parse(read("design/tokens/tokens.json"));
const winui = JSON.parse(read("design/tokens/winui.json"));
const generate = (t = tokens, w = winui): string => generateXaml(t, w);
const clone = <T>(o: T): T => JSON.parse(JSON.stringify(o));

describe("NewsTokens.g.xaml", () => {
  const committed = read("board/src/NewsBoard.App/Themes/NewsTokens.g.xaml");

  test("is byte-identical to a fresh generation (run `bun run tokens`)", () => {
    expect(committed).toBe(generate());
  });

  test("starts with the do-not-edit header, uses LF and ends with one newline", () => {
    expect(committed.split("\n")[0]).toBe(
      "<!-- GENERATED from tokens.json and winui.json by build.mjs. Do not edit by hand. -->",
    );
    expect(committed).not.toContain("\r");
    expect(committed.endsWith("</ResourceDictionary>\n")).toBe(true);
  });

  test("has Light, Dark and HighContrast theme dictionaries with the same News brushes", () => {
    const brushes = (theme: string) => {
      const block = committed.split(`<ResourceDictionary x:Key="${theme}">`)[1]?.split("</ResourceDictionary>")[0];
      expect(block, theme).toBeDefined();
      return [...(block as string).matchAll(/<SolidColorBrush x:Key="(News\w+Brush)"/g)].map((m) => m[1]);
    };
    expect(brushes("Dark")).toEqual(brushes("Light"));
    expect(brushes("HighContrast")).toEqual(brushes("Light"));
  });

  test("writes the dark value of a colour in Dark and the light value in Light", () => {
    expect(committed).toContain('<Color x:Key="NewsPaperColor">#FFF4F4F1</Color>');
    expect(committed).toContain('<Color x:Key="NewsPaperColor">#FF17181A</Color>');
    // Tokens with no dark value repeat the light one.
    expect(committed.match(/<Color x:Key="NewsChartSeqBlue100Color">#FFD9EAFC<\/Color>/g)?.length).toBe(2);
  });

  test("points HighContrast at Windows system colours", () => {
    expect(committed).toContain(
      '<SolidColorBrush x:Key="NewsPaperBrush" Color="{ThemeResource SystemColorWindowColor}"/>',
    );
    expect(committed).toContain(
      '<SolidColorBrush x:Key="NewsChartCat1Brush" Color="{ThemeResource SystemColorWindowTextColor}"/>',
    );
  });

  test("converts rem to epx and rounds line heights from the token", () => {
    expect(committed).toContain('<x:Double x:Key="NewsFontSizeUi">15</x:Double>');
    expect(committed).toContain('<x:Double x:Key="NewsBoardRowDouble">56</x:Double>');
    expect(committed).toContain('<CornerRadius x:Key="NewsRadiusControl">5</CornerRadius>');
    expect(committed).toContain('<x:String x:Key="NewsMotionFast">0:0:0.120</x:String>');
    const lineHeight = (style: string) =>
      committed.split(`<Style x:Key="${style}"`)[1]?.match(/Property="LineHeight" Value="(\d+)"/)?.[1];
    expect(["Caption", "Body", "Subtitle", "Title"].map((s) => lineHeight(`${s}TextBlockStyle`))).toEqual([
      "18",
      "22",
      "23",
      "29",
    ]);
  });

  test("overrides no Fluent key that Windows App SDK 2.7.0 lacks", () => {
    for (const key of ABSENT_IN_WINAPPSDK as string[]) expect(committed).not.toContain(`x:Key="${key}"`);
  });
});

describe("winui.json references", () => {
  test("generate without error: every token path, face and colour resolves", () => {
    expect(() => generate()).not.toThrow();
  });

  test("fail the build on a missing token", () => {
    const w = clone(winui);
    w.fluent.SystemAccentColor = "color.no-such-token";
    expect(() => generate(tokens, w)).toThrow(/"color.no-such-token" is not a colour token/);
  });

  test("fail the build on a style that names a missing face or line height", () => {
    const face = clone(winui);
    face.styles.BodyTextBlockStyle.face = "sans-999";
    expect(() => generate(tokens, face)).toThrow(/no face "sans-999"/);
    const lh = clone(winui);
    lh.styles.BodyTextBlockStyle.lineHeight = "font.line-height.nope";
    expect(() => generate(tokens, lh)).toThrow(/font.line-height.nope/);
  });

  test("fail the build, naming the key, on a Fluent key that is not in Windows App SDK 2.7.0", () => {
    const w = clone(winui);
    w.fluent.SystemFillColorAttentionBrush = "color.ink";
    expect(() => generate(tokens, w)).toThrow(
      /SystemFillColorAttentionBrush.*does not exist in Windows App SDK 2\.7\.0/,
    );
  });

  test("fail the build on a colour that is not #RRGGBB", () => {
    const t = clone(tokens);
    t.color.ink.$value = "rgb(0,0,0)";
    expect(() => generate(t, winui)).toThrow(/not #RRGGBB/);
  });

  test("tokens.json has the five Board line heights and every board.* size the plan lists", () => {
    for (const k of ["source", "label", "reading", "figure", "figure-s"])
      expect(typeof tokens.font["line-height"][k].$value, k).toBe("number");
    for (const k of [
      "row-dense",
      "row-double",
      "titlebar",
      "pane-nav",
      "window-min-width",
      "window-min-height",
      "stack-below",
    ])
      expect(tokens.board[k].$value.unit, k).toBe("px");
  });
});
