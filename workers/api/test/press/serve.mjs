// Starts the write API of entry.ts on Miniflare for a test in another process (Press's Rust tests), prints the line
// `news-api-press-test: http://127.0.0.1:<port>` on stdout (Wrangler writes its own lines there too), and stops when
// its stdin closes (the test ended or died) or on SIGTERM. Must run under Node: Wrangler's harness is unreachable from
// Bun (see workers/test-support/src/e2e.ts).
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { createTestHarness } from "wrangler";

process.env.WRANGLER_SEND_METRICS = "false";
process.env.WRANGLER_SEND_ERROR_REPORTS = "false";
process.env.WRANGLER_HIDE_BANNER = "true";

const server = createTestHarness({
  root: dirname(fileURLToPath(import.meta.url)),
  workers: [{ configPath: "./wrangler.jsonc" }],
});
const { url } = await server.listen();
process.stdout.write(`news-api-press-test: ${url.origin}\n`);

let closing = false;
const stop = async () => {
  if (closing) return;
  closing = true;
  await server.close().catch(() => {});
  process.exit(0);
};
process.stdin.on("end", stop);
process.stdin.on("close", stop);
process.stdin.resume();
process.on("SIGTERM", stop);
process.on("SIGINT", stop);
