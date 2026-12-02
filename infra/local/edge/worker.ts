// The local stand-in for the Cloudflare zone (infra/cloud/edge/routes.json) and the R2 custom domain. Only the mock
// deployment runs it; the live site has no such Worker. Same routes as the zone:
//   /2*                  straight from R2 (article files), no Worker or database; the bare path gets the 301 to the slash form
//   /mcp, /mcp/*         news-mcp
//   /v1/search           news-search (the live one sits on a hostname of its own)
//   everything else      news-site (listing pages, /shell/* and /_astro/* assets)
import { type OtelEnv, observed } from "../../../workers/shared/src/otel";

interface Env extends OtelEnv {
  PAGES: R2Bucket;
  NEWS_UPSTREAM_SITE: string;
  NEWS_UPSTREAM_MCP: string;
  NEWS_UPSTREAM_SEARCH: string;
}

const ARTICLE = /^\/2[0-9]{3}\//;
const BARE_ARTICLE = /^\/2[0-9]{3}\/[0-9]{2}\/[a-z0-9-]+$/;

async function article(env: Env, request: Request, path: string): Promise<Response> {
  if (request.method !== "GET" && request.method !== "HEAD") return new Response("Method not allowed", { status: 405 });
  if (BARE_ARTICLE.test(path)) return new Response(null, { status: 301, headers: { location: `${path}/` } });
  const key = path.slice(1) + (path.endsWith("/") ? "index.html" : "");
  const object = await env.PAGES.get(key);
  if (!object) return new Response("Not found", { status: 404, headers: { "content-type": "text/plain" } });
  const headers = new Headers({ "cache-control": "no-store" });
  object.writeHttpMetadata(headers);
  headers.set("cache-control", "no-store");
  headers.set("content-length", String(object.size));
  return new Response(request.method === "HEAD" ? null : object.body, { headers });
}

const proxy = (base: string, url: URL, request: Request) =>
  fetch(new Request(`${base}${url.pathname}${url.search}`, request));

export default {
  fetch: (request: Request, env: Env, ctx: ExecutionContext): Promise<Response> =>
    observed("news-edge", env, ctx, request, async () => {
      const url = new URL(request.url);
      const path = url.pathname;
      if (ARTICLE.test(path)) return article(env, request, path);
      if (path === "/mcp" || path.startsWith("/mcp/")) return proxy(env.NEWS_UPSTREAM_MCP, url, request);
      if (path === "/v1/search") return proxy(env.NEWS_UPSTREAM_SEARCH, url, request);
      return proxy(env.NEWS_UPSTREAM_SITE, url, request);
    }),
} satisfies ExportedHandler<Env>;
