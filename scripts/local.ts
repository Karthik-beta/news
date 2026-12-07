// `bun run local:up | local:down | local:reset`: the local mock deployment on Kiri (infra/local/docker-compose.yml).
// Every cloud piece of the live site as containers on 127.0.0.1, so a whole Edition can be run and read locally.
//   up     builds the image if needed, starts everything, checks it end to end, prints the two URLs and the write key
//   down   stops the containers; published pages and data stay in their volumes
//   smoke  runs the production smoke test (infra/cloud/smoke.ts) against the running mock, on a page it publishes
//          for the purpose and withdraws afterwards
//   reset  stops them, deletes the volumes (all local pages, search rows and reports) and drops the news_local database;
//          the write key is kept
// Runs under `bun --no-env-file`: nothing from .env reaches Docker Compose.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { smoke as productionSmoke } from "../infra/cloud/smoke";
import { makeBundle, makeMeta } from "../workers/shared/src/testing/fixtures";
import { newSecret } from "./env-file";
import { root, run } from "./lib";
import { dropLocalDatabase, ensureLocalDatabase, LOCAL_DB, localDb, masked, migrateLocalDatabase } from "./local-db";

const EDGE = Number(process.env.NEWS_LOCAL_EDGE_PORT || 8787);
const API = Number(process.env.NEWS_LOCAL_API_PORT || 8788);
export const SITE_URL = `http://127.0.0.1:${EDGE}`;
export const API_ORIGIN = `http://127.0.0.1:${API}`;
const KEY_FILE = join(root, ".local", "write-key.txt");

/** The generated local test key, made on first use. Gitignored (.local/; work/ is admin-only since #126), loopback only, never a real key. */
export function writeKey(): string {
  if (existsSync(KEY_FILE)) return readFileSync(KEY_FILE, "utf8").trim();
  mkdirSync(join(root, ".local"), { recursive: true });
  const key = `local-${newSecret()}${newSecret()}`; // 32+ characters, as the api requires
  writeFileSync(KEY_FILE, `${key}\n`);
  return key;
}

function compose(args: string[]): number {
  const r = spawnSync("docker", ["compose", "-f", "infra/local/docker-compose.yml", ...args], {
    cwd: root,
    stdio: "inherit",
    env: { ...process.env, NEWS_LOCAL_WRITE_KEY: writeKey() },
  });
  if (r.error) console.error(`✗ could not run docker: ${r.error.message}`);
  return r.status ?? 1;
}

function preflight(): string | undefined {
  if (!run("docker", ["info", "--format", "{{.ServerVersion}}"]).ok) return "Docker (Kiri) is not reachable";
  if (!run("docker", ["network", "inspect", "news_default"]).ok)
    return "the main stack is not up (the OTel collector's network news_default is missing): run `bun run infra:up` first";
  return undefined;
}

function apiCall(key: string, api: string) {
  return (path: string, idem: string, body: unknown) =>
    fetch(`${api}${path}`, {
      method: path.endsWith("/withdraw") ? "POST" : "PUT",
      headers: { authorization: `Bearer ${key}`, "idempotency-key": idem, "content-type": "application/json" },
      body: JSON.stringify(body),
      redirect: "manual",
    });
}

/** Publishes a tiny page through the api, reads it from the site, then withdraws it. Returns the first problem. */
export async function smoke(key = writeKey(), api = API_ORIGIN, site = SITE_URL): Promise<string | undefined> {
  const id = `smoke-${Date.now().toString(36)}`;
  const meta = makeMeta({
    id,
    title: `Local smoke check ${id}`,
    summary: "Written by bun run local:up; withdrawn at once.",
  });
  const bundle = await makeBundle(meta);
  const sha = bundle.manifest.bundle_sha256;
  const call = apiCall(key, api);
  const put = await call(`/v1/pages/${id}`, `${id}:1:${sha}`, bundle);
  if (!put.ok) return `api PUT /v1/pages answered ${put.status}: ${(await put.text()).slice(0, 300)}`;
  const page = await fetch(`${site}${meta.path}/`);
  const html = await page.text();
  if (!page.ok || !html.includes(meta.title)) return `site ${meta.path}/ answered ${page.status} without the page`;
  const latest = await fetch(`${site}/latest`);
  if (!latest.ok || !(await latest.text()).includes(meta.title))
    return `site /latest answered ${latest.status} without the page (the site Worker does not see what the api wrote)`;
  const gone = await call(`/v1/pages/${id}/withdraw`, `${id}:1:${sha}:withdraw`, { reason: "local smoke check" });
  if (!gone.ok) return `api withdraw answered ${gone.status}: ${(await gone.text()).slice(0, 300)}`;
  if ((await fetch(`${site}${meta.path}/`)).status !== 404)
    return `the withdrawn page is still served at ${meta.path}/`;
  return undefined;
}

/** The production smoke test against the mock. It needs a published page (the feed names the article), so one is published and withdrawn around it. */
export async function smokeSite(key = writeKey(), api = API_ORIGIN, site = SITE_URL): Promise<number> {
  const id = `prod-smoke-${Date.now().toString(36)}`;
  const meta = makeMeta({
    id,
    title: `Smoke test page ${id}`,
    summary: "Published by bun run local:smoke; withdrawn after.",
  });
  const bundle = await makeBundle(meta);
  const sha = bundle.manifest.bundle_sha256;
  const call = apiCall(key, api);
  const put = await call(`/v1/pages/${id}`, `${id}:1:${sha}`, bundle);
  if (!put.ok) {
    console.error(`api PUT /v1/pages answered ${put.status}: ${(await put.text()).slice(0, 300)}`);
    return 1;
  }
  try {
    return await productionSmoke(site, console.log);
  } finally {
    await call(`/v1/pages/${id}/withdraw`, `${id}:1:${sha}:withdraw`, { reason: "local smoke test" });
  }
}

async function up(): Promise<number> {
  const problem = preflight();
  if (problem) {
    console.error(`✗ ${problem}`);
    return 1;
  }
  // The local runs' own database, so nothing local is ever recorded in the live one (docs/local-deployment.md).
  let db: ReturnType<typeof localDb>;
  try {
    db = localDb();
  } catch (e) {
    console.error(`✗ ${e instanceof Error ? e.message : String(e)}`);
    return 1;
  }
  const dbProblem = ensureLocalDatabase(db) ?? migrateLocalDatabase(db);
  if (dbProblem) {
    console.error(`✗ ${dbProblem}`);
    return 1;
  }
  console.log(`✓ database ${LOCAL_DB} ready and migrated`);
  const status = compose(["up", "-d", "--build", "--wait"]);
  if (status !== 0) {
    console.error(
      "✗ the local deployment did not come up; `docker compose -f infra/local/docker-compose.yml logs` says why",
    );
    return status;
  }
  const bad = await smoke();
  if (bad) {
    console.error(`✗ smoke check failed: ${bad}`);
    return 1;
  }
  console.log(`
✓ local deployment is up and checked end to end (published a page through the api, read it from the site, withdrew it)

  Site (open in a browser)   ${SITE_URL}
  Write API origin           ${API_ORIGIN}      put NEWS_API_ORIGIN=${API_ORIGIN} in .env
  Database (local runs)      ${masked(db.url)}
                             put DATABASE_URL=<that URL, with the real password> in .env: local runs are recorded there, never in the live database
  Write key (local test)     ${writeKey()}
                             enter it in Board > Settings > Write API key (steps: docs/local-deployment.md)

  Stop: bun run local:down    Wipe all local pages: bun run local:reset    Events: bun run local:events`);
  return 0;
}

const command = process.argv[2];
if (import.meta.main) {
  if (command === "up") process.exit(await up());
  else if (command === "smoke") process.exit(await smokeSite());
  else if (command === "down") process.exit(compose(["down", "--remove-orphans"]));
  else if (command === "reset") {
    const status = compose(["down", "--volumes", "--remove-orphans"]);
    let dropped: string | undefined;
    try {
      dropped = dropLocalDatabase(localDb());
    } catch (e) {
      dropped = e instanceof Error ? e.message : String(e);
    }
    if (dropped) console.error(`✗ ${dropped}`);
    process.exit(status || (dropped ? 1 : 0));
  } else {
    console.error("usage: bun scripts/local.ts up | down | smoke | reset");
    process.exit(2);
  }
}
