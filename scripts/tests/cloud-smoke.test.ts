// infra/cloud/smoke.ts against a fake origin: no network.
import { describe, expect, test } from "bun:test";
import { smoke } from "../../infra/cloud/smoke";

const O = "https://news.example.test";
const feedOf = (o: string) =>
  `<rss><channel><item><title>t</title><link>${o}/2026/11/a-page</link></item></channel></rss>`;

function site(overrides: Record<string, () => Response> = {}, O = "https://news.example.test") {
  const calls: string[] = [];
  const routes: Record<string, () => Response> = {
    "/robots.txt": () => new Response(`Sitemap: ${O}/sitemap.xml\n`),
    "/": () => new Response("<html>home"),
    "/latest": () => new Response("<html>hub"),
    "/search?q=inflation": () => new Response("<html>search"),
    "/sitemap.xml": () => new Response("<sitemapindex>"),
    "/mcp": () => Response.json({ jsonrpc: "2.0", id: 1, result: { tools: [{ name: "search_pages" }] } }),
    "/rss.xml": () => new Response(feedOf(O)),
    "/2026/11/a-page": () => new Response(null, { status: 301, headers: { location: "/2026/11/a-page/" } }),
    "/2026/11/a-page/": () => new Response("<title>article</title>"),
    "/shell/site.css": () =>
      new Response("a{}", { headers: { "cache-control": "public, max-age=300, must-revalidate" } }),
    "/shell/islands.js": () =>
      new Response("1", { headers: { "cache-control": "public, max-age=300, must-revalidate" } }),
    ...overrides,
  };
  const fetchFn = async (url: string) => {
    const path = url.slice(O.length);
    calls.push(path);
    return routes[path]?.() ?? new Response("nope", { status: 404 });
  };
  return { fetchFn, calls };
}
const noWait = async () => {};

describe("production smoke test", () => {
  test("passes when every check answers, and fetches the article named by the feed", async () => {
    const { fetchFn, calls } = site();
    const out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), fetchFn, noWait)).toBe(0);
    expect(out.every((l) => l.startsWith("ok"))).toBe(true);
    expect(out.length).toBe(7);
    expect(calls).toContain("/2026/11/a-page/");
  });

  test("fails when the bare article path does not answer 301 to the slash form", async () => {
    const { fetchFn } = site({ "/2026/11/a-page": () => new Response("<html>article") });
    const out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), fetchFn, noWait, 1)).toBe(1);
    expect(out.join("\n")).toContain("/2026/11/a-page answered 200 to null, not 301 to /2026/11/a-page/");
  });

  test("fails when a shell asset is missing or served immutable", async () => {
    const immutable = () =>
      new Response("a{}", { headers: { "cache-control": "public, max-age=31536000, immutable" } });
    let out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), site({ "/shell/site.css": immutable }).fetchFn, noWait, 1)).toBe(1);
    expect(out.join("\n")).toContain("/shell/site.css is served immutable");
    out = [];
    const gone = () => new Response("nope", { status: 404 });
    expect(await smoke(O, (l) => out.push(l), site({ "/shell/islands.js": gone }).fetchFn, noWait, 1)).toBe(1);
    expect(out.join("\n")).toContain("/shell/islands.js answered 404");
  });

  test("fails on a down page, retrying first", async () => {
    let n = 0;
    const { fetchFn } = site({
      "/latest": () => {
        n++;
        return new Response("err", { status: 503 });
      },
    });
    const out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), fetchFn, noWait)).toBe(1);
    expect(n).toBe(3);
    expect(out.join("\n")).toContain("FAIL hub (latest): /latest answered 503");
  });

  test("fails when MCP lists no tools or the feed has no page", async () => {
    const { fetchFn } = site({
      "/mcp": () => Response.json({ result: { tools: [] } }),
      "/rss.xml": () => new Response("<rss><channel></channel></rss>"),
    });
    const out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), fetchFn, noWait, 1)).toBe(2);
    expect(out.join("\n")).toContain("no article to fetch");
  });

  test("fails when a page sets a cookie", async () => {
    const { fetchFn } = site({
      "/": () => new Response("<html>home", { headers: { "set-cookie": "_ga=1; Path=/" } }),
    });
    const out: string[] = [];
    expect(await smoke(O, (l) => out.push(l), fetchFn, noWait, 1)).toBe(1);
    expect(out.join("\n")).toContain("FAIL home: / sets a cookie");
  });

  test("accepts the local mock's http origin, and no other plain http", async () => {
    const local = "http://127.0.0.1:8787";
    expect(await smoke(local, () => {}, site({}, local).fetchFn, noWait)).toBe(0);
    await expect(smoke("http://127.0.0.1.example.test", () => {}, site().fetchFn, noWait)).rejects.toThrow("https");
  });

  test("refuses an origin that is not a bare https host", async () => {
    await expect(smoke("http://news.example.test", () => {}, site().fetchFn, noWait)).rejects.toThrow("https");
    await expect(smoke(`${O}/path`, () => {}, site().fetchFn, noWait)).rejects.toThrow("https");
  });
});
