// news-api: the write API used by `news publish` and `news home publish` (TD "Cloud services"; ADRs 0004–0006).
// One secret key, schema-checked input, idempotent writes to R2, DynamoDB and D1, then cache purges.
// The handlers live in app.ts; this file only builds their dependencies from the Worker's bindings.
import { type OtelEnv, observed } from "@news/worker-shared/otel";
import { handle } from "./app";
import { depsFromEnv, type Env } from "./deps";

export default {
  // `observed` is a no-op unless NEWS_OTEL_ENDPOINT is set, which only the local mock deployment does.
  async fetch(request: Request, env: Env & OtelEnv, ctx: ExecutionContext): Promise<Response> {
    return observed("news-api", env, ctx, request, () => handle(depsFromEnv(env), request));
  },
} satisfies ExportedHandler<Env>;
