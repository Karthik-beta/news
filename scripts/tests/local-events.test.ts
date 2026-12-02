import { describe, expect, test } from "bun:test";
import { interval, parseArgs, queries, table } from "../local-events";

describe("local:events arguments", () => {
  test("defaults to the local deployment, the last day, text output", () => {
    expect(parseArgs([])).toEqual({ run: "", since: "24h", deployment: "local", json: false });
  });

  test("takes a run, a window, a deployment and --json", () => {
    expect(parseArgs(["--run", "r_da0646ed", "--since", "90m", "--deployment", "live", "--json"])).toEqual({
      run: "r_da0646ed",
      since: "90m",
      deployment: "live",
      json: true,
    });
  });

  test("refuses anything that could reach the SQL", () => {
    expect(() => parseArgs(["--since", "1h; DROP TABLE news.events"])).toThrow("--since");
    expect(() => parseArgs(["--run", "x' OR 1=1 --"])).toThrow("--run");
    expect(() => parseArgs(["--deployment", "local'"])).toThrow("--deployment");
    expect(() => parseArgs(["--nope"])).toThrow("unknown option");
  });

  test("windows become ClickHouse intervals", () => {
    expect(interval("30m")).toBe("30 MINUTE");
    expect(interval("1h")).toBe("1 HOUR");
    expect(interval("7d")).toBe("7 DAY");
  });
});

describe("local:events queries", () => {
  const o = { run: "", since: "1h", deployment: "local", json: false };

  test("every section filters on the deployment and the window", () => {
    for (const [name, sql] of Object.entries(queries(o, ""))) {
      expect(sql, name).toContain("'local'");
      expect(sql, name).toContain("INTERVAL 1 HOUR");
    }
  });

  test("a run narrows the step, job and AI sections, and drops the Worker requests from the slowest list", () => {
    const sql = queries({ ...o, run: "r_1" }, "0b7a0000-0000-4000-8000-000000000001");
    expect(sql.steps).toContain("SpanAttributes['run_id'] = '0b7a0000-0000-4000-8000-000000000001'");
    expect(sql.ai_calls).toContain("run_id = '0b7a0000-0000-4000-8000-000000000001'");
    expect(sql.slowest).toContain("AND 0");
  });
});

describe("table", () => {
  test("aligns text left and numbers right, and says when there is nothing", () => {
    expect(table([])).toBe("  (nothing recorded)");
    expect(
      table([
        { step: "A1", calls: 3, ms: 12.345 },
        { step: "A12", calls: 10, ms: 7 },
      ]),
    ).toBe(["  step  calls     ms", "  ----  -----  -----", "  A1        3  12.35", "  A12      10      7"].join("\n"));
  });
});
