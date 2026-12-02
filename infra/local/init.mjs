// One-shot setup of the local mock deployment, safe to run again: the DynamoDB table (the single-table layout of
// DynamoDbLocal.createSingleTable in workers/test-support), then the local D1 databases with their real migrations.
// The R2 bucket needs nothing: Miniflare creates it on first use.
import { spawnSync } from "node:child_process";
import { AwsClient } from "aws4fetch";

const endpoint = `http://${process.env.NEWS_DYNAMODB_UPSTREAM ?? "news-local-dynamodb:8000"}`;
const table = process.env.NEWS_DYNAMODB_TABLE ?? "news-local";
const aws = new AwsClient({
  accessKeyId: process.env.NEWS_DYNAMODB_ACCESS_KEY_ID ?? "AKIDLOCAL",
  secretAccessKey: process.env.NEWS_DYNAMODB_SECRET_ACCESS_KEY ?? "local",
  region: process.env.NEWS_DYNAMODB_REGION ?? "us-east-1",
  service: "dynamodb",
  retries: 0,
});

async function dynamo(operation, body) {
  const res = await aws.fetch(endpoint, {
    method: "POST",
    headers: { "content-type": "application/x-amz-json-1.0", "x-amz-target": `DynamoDB_20120810.${operation}` },
    body: JSON.stringify(body),
  });
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(`${operation}: ${json.__type ?? res.status} ${json.message ?? ""}`.trim());
  return json;
}

for (let attempt = 1; ; attempt++) {
  try {
    const { TableNames } = await dynamo("ListTables", {});
    if (!TableNames.includes(table)) {
      await dynamo("CreateTable", {
        TableName: table,
        BillingMode: "PAY_PER_REQUEST",
        AttributeDefinitions: [
          { AttributeName: "PK", AttributeType: "S" },
          { AttributeName: "SK", AttributeType: "S" },
        ],
        KeySchema: [
          { AttributeName: "PK", KeyType: "HASH" },
          { AttributeName: "SK", KeyType: "RANGE" },
        ],
      });
      console.log(`created table ${table}`);
    } else console.log(`table ${table} exists`);
    break;
  } catch (e) {
    if (attempt >= 30) throw e;
    await new Promise((r) => setTimeout(r, 1000));
  }
}

const wrangler = "/app/node_modules/wrangler/bin/wrangler.js";
for (const db of ["news-search-2025-local", "news-search-2026-local", "news-search-2027-local", "news-reports-local"]) {
  const r = spawnSync(
    process.execPath,
    [
      wrangler,
      "d1",
      "migrations",
      "apply",
      db,
      "--local",
      "--persist-to",
      "/data",
      "-c",
      "/app/workers/api/wrangler.jsonc",
      "--env",
      "mock",
    ],
    { stdio: "inherit" },
  );
  if (r.status !== 0) process.exit(r.status ?? 1);
}
console.log("local deployment initialised");
