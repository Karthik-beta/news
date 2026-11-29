// Unit tests (inside workerd): Press's sender dies after the API accepted a write and before it marked the outbox row
// sent (Bureau §3.12). The row is still `ready`, so the next drain sends the same Idempotency-Key and the same bytes.
// The worst case for the API is when the replay record was never stored either (the Worker died after the commit):
// the retry is a fresh run of the operation, and it must leave the page exactly as the first run did.

import { makeBundle, makeMeta } from "@news/worker-shared/testing/fixtures";
import { describe, expect, it } from "vitest";
import { expectItemsValid, harness } from "./testing";

type H = ReturnType<typeof harness>;

const code = async (r: Response) => ((await r.clone().json()) as { error?: { code: string } }).error?.code;
/**
 * Everything but the idempotency bookkeeping, in a stable order: "the page's state". The write stamps (`written_at`,
 * and the path claim's `created_at`) are the run's own clock, so a re-run later re-stamps them; nothing else may move.
 */
const state = (h: H) =>
  JSON.stringify(
    h.table
      .dump()
      .filter((i) => !String(i.PK).startsWith("IDEM#"))
      .map(({ written_at: _w, ...i }) => (i.type === "path_claim" ? { ...i, created_at: "" } : i))
      .sort((a, b) => `${a.PK}|${a.SK}`.localeCompare(`${b.PK}|${b.SK}`)),
  );
const files = (h: H) => [...h.bucket.objects.keys()].sort();
const latest = (h: H) => h.table.dump().find((i) => i.PK === "PAGE#test-page" && i.SK === "LATEST");

/** The Worker commits the write, then dies before it stores the replay record (and the sender never hears back). */
function dieBeforeReplayRecord(h: H) {
  const put = h.table.put.bind(h.table);
  h.table.put = async (item, cond) => {
    if (String(item.PK).startsWith("IDEM#") && item.state === "done") throw new Error("killed (test)");
    return put(item, cond);
  };
  return () => {
    h.table.put = put;
  };
}

/** What the sender's retry loop sees: the same key and bytes again, until the pending record goes stale. */
async function resendAfterStale(h: H, method: string, path: string, body: unknown, key: string) {
  const early = await h.call(method, path, { body, key });
  expect(early.status).toBe(409);
  expect(await code(early)).toBe("idempotency_in_progress");
  expect(early.headers.get("retry-after")).toBe("5");
  h.setNow("2026-11-12T10:05:00Z");
  return h.call(method, path, { body, key });
}

describe("a put whose replay record was never stored", () => {
  it("the resend publishes nothing twice: one version, one hub entry, one search row, the same files", async () => {
    const h = harness();
    const bundle = await makeBundle();
    const key = "test-page:1:aaaaaaaa";
    const restore = dieBeforeReplayRecord(h);
    const first = await h.call("PUT", "/v1/pages/test-page", { body: bundle, key });
    expect(first.status).toBe(200); // the API reports success; only its record is missing
    restore();
    const before = state(h);
    const objects = files(h);
    const firstBody = (await first.json()) as Record<string, unknown>;

    // A resend while the first run could still be going is told to wait, and writes nothing.
    const writes = h.writeCount();
    const early = await h.call("PUT", "/v1/pages/test-page", { body: bundle, key });
    expect(await code(early)).toBe("idempotency_in_progress");
    expect(h.writeCount()).toBe(writes);

    h.setNow("2026-11-12T10:05:00Z");
    const retry = await h.call("PUT", "/v1/pages/test-page", { body: bundle, key });
    expect(retry.status).toBe(200);
    const { purged: _a, ...a } = firstBody as { purged: string[] };
    const { purged: _b, ...b } = (await retry.json()) as { purged: string[] };
    expect(b).toEqual(a);
    expect(state(h)).toBe(before);
    expect(files(h)).toEqual(objects);
    expect(h.table.dump().filter((i) => i.type === "hub_entry" && i.PK === "HUB#latest")).toHaveLength(1);
    expect(h.search.rows.size).toBe(1);
    expect(latest(h)).toMatchObject({ version: 1, status: "published" });
    expectItemsValid(h.table.dump());

    // And now the replay record exists: the next resend is a pure replay.
    const done = h.writeCount();
    const again = await h.call("PUT", "/v1/pages/test-page", { body: bundle, key });
    expect(again.headers.get("idempotent-replayed")).toBe("true");
    expect(h.writeCount()).toBe(done);
  });

  it("v2 over a live v1: the resend leaves v2 live, v1's record kept, and the old row's late resend is refused", async () => {
    const h = harness();
    expect(
      (await h.call("PUT", "/v1/pages/test-page", { body: await makeBundle(), key: "test-page:1:aaaaaaaa" })).status,
    ).toBe(200);
    const v2 = await makeBundle(makeMeta({ version: 2, title: "Revised title" }));
    const restore = dieBeforeReplayRecord(h);
    expect((await h.call("PUT", "/v1/pages/test-page", { body: v2, key: "test-page:2:bbbbbbbb" })).status).toBe(200);
    restore();
    const before = state(h);

    const retry = await resendAfterStale(h, "PUT", "/v1/pages/test-page", v2, "test-page:2:bbbbbbbb");
    expect(retry.status).toBe(200);
    expect(await retry.json()).toMatchObject({ page_id: "test-page", version: 2, status: "published" });
    expect(state(h)).toBe(before);
    expect(latest(h)).toMatchObject({ version: 2, title: "Revised title" });
    expect(h.table.dump().filter((i) => i.PK === "PAGE#test-page" && String(i.SK).startsWith("V#"))).toHaveLength(2);
    expect(h.table.dump().filter((i) => i.type === "hub_entry" && i.PK === "HUB#latest")).toHaveLength(1);

    // v1's own row, resent after v2 went live (a stale key): a 4xx, never a rollback.
    const stale = await h.call("PUT", "/v1/pages/test-page", { body: await makeBundle(), key: "test-page:1:cccccccc" });
    expect([stale.status, await code(stale)]).toEqual([409, "version_conflict"]);
    expect(latest(h)).toMatchObject({ version: 2, title: "Revised title" });
    expectItemsValid(h.table.dump());
  });

  it("a failed purge on the first run, then the kill: the resend still purges every URL the put touched", async () => {
    const h = harness();
    const bundle = await makeBundle();
    h.purger.failNext = true;
    expect((await h.call("PUT", "/v1/pages/test-page", { body: bundle, key: "test-page:1:aaaaaaaa" })).status).toBe(
      502,
    );
    const retry = await h.call("PUT", "/v1/pages/test-page", { body: bundle, key: "test-page:1:aaaaaaaa" });
    expect(retry.status).toBe(200);
    expect(h.purger.calls.length).toBe(1);
    expect(((await retry.json()) as { purged: string[] }).purged.length).toBeGreaterThan(0);
  });

  it("another sender run with a new key but the same live bundle is fine; the same key with other bytes is a 409", async () => {
    const h = harness();
    const bundle = await makeBundle();
    await h.call("PUT", "/v1/pages/test-page", { body: bundle, key: "test-page:1:aaaaaaaa" });
    const before = state(h);
    expect((await h.call("PUT", "/v1/pages/test-page", { body: bundle, key: "test-page:1:dddddddd" })).status).toBe(
      200,
    );
    expect(state(h)).toBe(before);
    const other = await makeBundle(makeMeta({ title: "Another" }));
    const reused = await h.call("PUT", "/v1/pages/test-page", { body: other, key: "test-page:1:aaaaaaaa" });
    expect([reused.status, await code(reused)]).toEqual([409, "idempotency_key_reused"]);
    expect(state(h)).toBe(before);
  });
});

describe("an index promotion or withdrawal whose replay record was never stored", () => {
  it("index: the resend leaves one promoted page, one set of hub entries, one search row", async () => {
    const h = harness();
    await h.call("PUT", "/v1/pages/test-page", { body: await makeBundle(), key: "test-page:1:aaaaaaaa" });
    const body = { index_status: "index" };
    const restore = dieBeforeReplayRecord(h);
    const first = await h.call("POST", "/v1/pages/test-page/index", { body, key: "test-page:1:aaaaaaaa:index" });
    expect(first.status).toBe(200);
    restore();
    const before = state(h);
    const retry = await resendAfterStale(h, "POST", "/v1/pages/test-page/index", body, "test-page:1:aaaaaaaa:index");
    expect(retry.status).toBe(200);
    expect(await retry.json()).toMatchObject({ index_status: "index", status: "published" });
    expect(state(h)).toBe(before);
    expect(h.search.rows.get("test-page")?.index_status).toBe("index");
    expectItemsValid(h.table.dump());
  });

  it("withdraw: the resend leaves the page withdrawn, once, with nothing public left", async () => {
    const h = harness();
    await h.call("PUT", "/v1/pages/test-page", { body: await makeBundle(), key: "test-page:1:aaaaaaaa" });
    const body = { reason: "wrong figure" };
    const restore = dieBeforeReplayRecord(h);
    expect(
      (await h.call("POST", "/v1/pages/test-page/withdraw", { body, key: "test-page:1:aaaaaaaa:withdraw" })).status,
    ).toBe(200);
    restore();
    const before = state(h);
    const retry = await resendAfterStale(
      h,
      "POST",
      "/v1/pages/test-page/withdraw",
      body,
      "test-page:1:aaaaaaaa:withdraw",
    );
    expect(retry.status).toBe(200);
    expect(await retry.json()).toMatchObject({ version: 1, status: "withdrawn" });
    expect(state(h)).toBe(before);
    expect(latest(h)).toMatchObject({ status: "withdrawn" });
    expect(h.search.rows.has("test-page")).toBe(false);
    expect(h.table.dump().filter((i) => i.type === "hub_entry")).toHaveLength(0);
  });
});
