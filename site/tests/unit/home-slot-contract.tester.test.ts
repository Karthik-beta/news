// Tester (#11, home components): the slot the home components take and the slot the stored curation holds
// (contracts/cloud/curation.v1.schema.json, "slot") both name a page and at most one figure or chart of it, by ID,
// and nothing else. No field in either can carry a curator's words. The rendered-text side (fly title, headline,
// summary and figure equal the record's) is in tests/component/page-lists*.test.tsx.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { z } from "zod/v4";
import { homeSlotProps } from "../../src/components/StoryItem/slot";
import { siteRoot } from "../support/tokens";

const contract = (file: string) => JSON.parse(readFileSync(join(siteRoot, "../contracts/cloud", file), "utf8"));
const stored = contract("curation.v1.schema.json").$defs.slot as {
  additionalProperties: boolean;
  properties: Record<string, { $ref: string }>;
};
const common = contract("common.schema.json").$defs as Record<string, { type: string; pattern: string }>;
const storedPattern = (key: string) => {
  const ref = stored.properties[key]?.$ref.split("/").at(-1) ?? "";
  return common[ref] as { type: string; pattern: string };
};
const props = z.toJSONSchema(homeSlotProps) as {
  additionalProperties?: boolean;
  properties: Record<string, { pattern?: string; anyOf?: { pattern?: string }[] }>;
};
const propPattern = (key: string) => {
  const p = props.properties[key];
  return p?.pattern ?? p?.anyOf?.find((x) => x.pattern)?.pattern ?? "";
};

const SENTENCES = ["Apple made a lot of money", "Rates cut!", "Best quarter ever.", "a b"];

describe("home slot: IDs only, in the stored curation and in the components' props", () => {
  it("both take the same three fields, one to one, and refuse any other", () => {
    expect(stored.additionalProperties).toBe(false);
    expect(Object.keys(stored.properties).sort()).toEqual(["chart_id", "figure_id", "page_id"]);
    expect(props.additionalProperties).toBe(false);
    expect(Object.keys(props.properties).sort()).toEqual(["chart", "figure", "pageId"]);
  });

  it.each([
    ["page_id", "pageId"],
    ["figure_id", "figure"],
    ["chart_id", "chart"],
  ])("%s / %s: an anchored ID pattern on both sides, and no sentence fits either", (key, prop) => {
    const s = storedPattern(key);
    expect(s.type).toBe("string");
    for (const pattern of [s.pattern, propPattern(prop)]) {
      expect(pattern, `${key}: anchored`).toMatch(/^\^.*\$$/);
      expect(pattern, `${key}: no spaces`).not.toMatch(/\\s| /);
      for (const words of SENTENCES) expect(new RegExp(pattern).test(words), `${pattern} ${words}`).toBe(false);
    }
  });

  it("the page ID pattern is the contract's, character for character", () => {
    expect(propPattern("pageId")).toBe(storedPattern("page_id").pattern);
  });

  // HS-1 (minor, open): the chart ID patterns differ. The contract takes lower-case IDs that may start with a digit
  // (^[a-z0-9][a-z0-9-]{0,63}$); the props take IDs that start with a letter, either case. A stored "2024-rates"
  // fails the props; a "RatePath" in the props fails the store. Nothing parses curation with the props at run time
  // (home/compose.ts passes chart_id through), so no page breaks today. Flip to `it` once the two agree.
  it.fails("HS-1: every chart ID the stored curation accepts, the props accept, and the other way round", () => {
    const stored = new RegExp(storedPattern("chart_id").pattern);
    const prop = new RegExp(propPattern("chart"));
    for (const id of ["chart", "path", "2024-rates", "RatePath"]) {
      expect(prop.test(id), `props ${id}`).toBe(stored.test(id));
    }
  });
});
