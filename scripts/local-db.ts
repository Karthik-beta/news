// The local deployment's own PostgreSQL database (`news_local`), so a local run never marks pages published in the real
// `news` database. Created in the existing news-postgres container and migrated with the CLI's own `news db migrate`.
// Nothing here connects to, or writes into, the live database: the new name is built from DATABASE_URL and refused when it
// would be the same.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { getEnvValue } from "./env-file";
import { root } from "./lib";

export const LOCAL_DB = "news_local";
const DB_NAME = /^[a-z_][a-z0-9_]*$/;

/** DATABASE_URL with its database name replaced by `news_local` (unchanged when it already names it). */
export function localDatabaseUrl(url: string, name = LOCAL_DB): string {
  if (!DB_NAME.test(name)) throw new Error("invalid database name");
  const u = new URL(url);
  if (!/^postgres(ql)?:$/.test(u.protocol)) throw new Error("DATABASE_URL is not a postgres:// URL");
  u.pathname = `/${name}`;
  return u.toString();
}

/** The URL with its password hidden, for printing. */
export const masked = (url: string): string => {
  const u = new URL(url);
  if (u.password) u.password = "***";
  return u.toString();
};

export interface LocalDb {
  container: string;
  user: string;
  url: string;
  schema: string;
}

/** DATABASE_URL and NEWS_DB_SCHEMA from the environment, else the repository's .env. */
export function localDb(environ: Record<string, string | undefined> = process.env, dotenv?: string): LocalDb {
  const text = dotenv ?? (existsSync(join(root, ".env")) ? readFileSync(join(root, ".env"), "utf8") : "");
  const live = environ.DATABASE_URL || getEnvValue(text, "DATABASE_URL");
  if (!live) throw new Error("DATABASE_URL is not set: run `bun run setup`");
  return {
    container: environ.NEWS_PG_CONTAINER || "news-postgres",
    user: decodeURIComponent(new URL(live).username) || "news",
    url: localDatabaseUrl(live),
    schema: environ.NEWS_DB_SCHEMA || getEnvValue(text, "NEWS_DB_SCHEMA") || "news",
  };
}

function psql(db: LocalDb, database: string, sql: string, input?: string) {
  const args = ["exec", "-i", db.container, "psql", "-U", db.user, "-d", database, "-v", "ON_ERROR_STOP=1", "-tA"];
  const r = spawnSync("docker", [...args, ...(input === undefined ? ["-c", sql] : [])], {
    encoding: "utf8",
    input,
  });
  return { ok: r.status === 0, out: (r.stdout ?? "").trim(), err: `${r.stderr ?? ""}${r.error?.message ?? ""}`.trim() };
}

/** Creates `news_local` when missing and installs the extensions the migrations need. Returns the first problem. */
export function ensureLocalDatabase(db: LocalDb): string | undefined {
  const found = psql(db, "postgres", `SELECT 1 FROM pg_database WHERE datname = '${LOCAL_DB}'`);
  if (!found.ok) return `cannot reach PostgreSQL in ${db.container}: ${found.err.split("\n")[0]}`;
  if (found.out !== "1") {
    const made = psql(db, "postgres", `CREATE DATABASE ${LOCAL_DB}`);
    if (!made.ok) return `cannot create ${LOCAL_DB}: ${made.err.split("\n")[0]}`;
  }
  const ext = psql(db, LOCAL_DB, "", readFileSync(join(root, "infra/postgres/init/001_extensions.sql"), "utf8"));
  return ext.ok ? undefined : `cannot install the extensions in ${LOCAL_DB}: ${ext.err.split("\n")[0]}`;
}

/** `news db migrate` against `news_local`: the same migration path as `bun run setup`. Returns the first problem. */
export function migrateLocalDatabase(db: LocalDb, cli = join(root, "cli/target/debug/news")): string | undefined {
  const exe = [cli, `${cli}.exe`].find((p) => existsSync(p));
  if (!exe) return "the CLI is not built: run `cargo build` in cli/ (bun run setup does it)";
  // Then the source registry, as `bun run setup` does after migrating: Edition refuses to run with no registry.
  for (const args of [
    ["db", "migrate"],
    ["sources", "sync"],
  ]) {
    const r = spawnSync(exe, args, {
      cwd: root,
      encoding: "utf8",
      env: { ...process.env, DATABASE_URL: db.url, NEWS_DB_SCHEMA: db.schema, NEWS_TELEMETRY: "off" },
    });
    if (r.status !== 0) return `news ${args.join(" ")} on ${LOCAL_DB} failed: ${(r.stdout ?? "").slice(0, 300)}`;
  }
  return undefined;
}

/** Drops `news_local` (and only that name), disconnecting anything still using it. */
export function dropLocalDatabase(db: LocalDb): string | undefined {
  const r = psql(db, "postgres", `DROP DATABASE IF EXISTS ${LOCAL_DB} WITH (FORCE)`);
  return r.ok ? undefined : `cannot drop ${LOCAL_DB}: ${r.err.split("\n")[0]}`;
}
