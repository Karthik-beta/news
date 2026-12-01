// Records the read-only commands from the running Bureau service into fixture files:
//   node contracts/hotline/record.mjs <dir>
// One request per connection (the service closes idle ones after 60 s). The output is real data from
// this laptop: read it before committing any of it. H-tier commands are refused to everything but Board,
// so their fixtures are written by hand (README, "Updating the contract").
import { mkdirSync, writeFileSync } from "node:fs";
import { connect } from "node:net";
import { join } from "node:path";

const PIPE = String.raw`\\.\pipe\news-hotline`;
const READS = [
  ["service.ping", {}],
  ["status", {}],
  ["run.list", { limit: 20 }],
  ["lineup.list", {}],
  ["standing.get", {}],
  ["standing.history", { limit: 5 }],
  ["docker.status", {}],
  ["service.log", { limit: 50 }],
];

function call(cmd, args) {
  return new Promise((resolve, reject) => {
    const request = { v: 1, id: `rec-${cmd}`, cmd, args };
    const body = Buffer.from(JSON.stringify(request));
    const head = Buffer.alloc(4);
    head.writeUInt32LE(body.length);
    const s = connect(PIPE);
    let buf = Buffer.alloc(0);
    s.on("connect", () => s.write(Buffer.concat([head, body])));
    s.on("data", (d) => {
      buf = Buffer.concat([buf, d]);
      if (buf.length >= 4 && buf.length >= 4 + buf.readUInt32LE(0)) {
        s.end();
        resolve({ request, reply: JSON.parse(buf.subarray(4, 4 + buf.readUInt32LE(0)).toString("utf8")) });
      }
    });
    s.on("error", reject);
  });
}

const dir = process.argv[2];
if (!dir) throw new Error("usage: record.mjs <dir>");
mkdirSync(dir, { recursive: true });
for (const [cmd, args] of READS) {
  const { request, reply } = await call(cmd, args);
  const note = "Recorded from the running service; review before committing.";
  writeFileSync(
    join(dir, `${cmd}.json`),
    `${JSON.stringify({ cmd, cases: [{ name: "recorded", note, request, reply }] }, null, 2)}\n`,
  );
  console.log(cmd, reply.envelope.ok ? "ok" : `error ${reply.envelope.error.code}`);
}
