import { describe, expect, test } from "bun:test";
import { localDatabaseUrl, localDb, masked } from "../local-db";

describe("local database name", () => {
  test("swaps only the database name, keeping host, port, user and password", () => {
    expect(localDatabaseUrl("postgres://news:pw@127.0.0.1:5433/news")).toBe(
      "postgres://news:pw@127.0.0.1:5433/news_local",
    );
    expect(localDatabaseUrl("postgres://news:pw@127.0.0.1:5433/news_local")).toBe(
      "postgres://news:pw@127.0.0.1:5433/news_local",
    );
  });

  test("refuses anything that is not a postgres URL or a safe name", () => {
    expect(() => localDatabaseUrl("http://127.0.0.1/news")).toThrow("postgres");
    expect(() => localDatabaseUrl("postgres://u@h/news", "news; drop")).toThrow("invalid");
  });

  test("never targets the live database: the result always names news_local", () => {
    for (const live of ["postgres://a:b@h:1/news", "postgres://a:b@h:1/other", "postgres://a:b@h:1"]) {
      expect(new URL(localDatabaseUrl(live)).pathname).toBe("/news_local");
    }
  });

  test("masks the password for printing", () => {
    expect(masked("postgres://news:hunter2@127.0.0.1:5433/news_local")).not.toContain("hunter2");
  });

  test("reads DATABASE_URL, the schema and the user from the environment or .env text", () => {
    const db = localDb({}, "DATABASE_URL=postgres://dev:pw@127.0.0.1:5433/news\nNEWS_DB_SCHEMA=news_dev\n");
    expect(db).toEqual({
      container: "news-postgres",
      user: "dev",
      url: "postgres://dev:pw@127.0.0.1:5433/news_local",
      schema: "news_dev",
    });
    expect(() => localDb({}, "")).toThrow("DATABASE_URL is not set");
  });
});
