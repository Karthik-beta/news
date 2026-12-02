// Container entrypoint of the local mock deployment: `entrypoint.mjs <command> [args...]`.
//
// 1. DynamoDB: the Workers accept only the official AWS endpoint or a loopback address (workers/shared/src/dynamo/client.ts),
//    never a host name such as `dynamodb`. NEWS_DYNAMODB_UPSTREAM=host:port makes this container answer on 127.0.0.1:8000 and
//    forward to it, so the Workers run unmodified.
// 2. `wrangler dev ...`: every NEWS_* variable of the container is handed to the Worker as a `--var` (the write key, the
//    DynamoDB Local settings, the origins, the collector), so none of them is written into a wrangler config.
import { spawn } from "node:child_process";
import net from "node:net";

const upstream = process.env.NEWS_DYNAMODB_UPSTREAM;
if (upstream) {
  const [host, port] = upstream.split(":");
  net
    .createServer((client) => {
      const target = net.connect(Number(port), host);
      client.pipe(target).pipe(client);
      const close = () => {
        client.destroy();
        target.destroy();
      };
      client.on("error", close);
      target.on("error", close);
    })
    .listen(8000, "127.0.0.1");
}

const [command, ...args] = process.argv.slice(2);
if (!command) {
  console.error("usage: entrypoint.mjs <wrangler|node|bun> [args...]");
  process.exit(2);
}

let argv = args;
let bin = command;
if (command === "wrangler") {
  const wrangler = "/app/node_modules/wrangler/bin/wrangler.js";
  const vars = Object.entries(process.env)
    .filter(([k, v]) => k.startsWith("NEWS_") && k !== "NEWS_DYNAMODB_UPSTREAM" && v)
    .flatMap(([k, v]) => ["--var", `${k}:${v}`]);
  bin = process.execPath;
  argv = [wrangler, ...args, ...(args[0] === "dev" ? vars : [])];
}

const child = spawn(bin, argv, { stdio: "inherit", env: process.env });
for (const signal of ["SIGTERM", "SIGINT"]) process.on(signal, () => child.kill(signal));
child.on("exit", (code) => process.exit(code ?? 1));
