# The image behind every Worker container of the local mock deployment (api, site, mcp, search, edge) and its init step.
# Build context is the repository root: `docker compose -f infra/local/docker-compose.yml build` (bun run local:up does it).
# Debian, not Alpine: workerd (what `wrangler dev --local` runs) needs glibc. Node runs wrangler; Bun installs and builds
# (the same split as the repo: Astro runs under Bun, wrangler under Node).
FROM node:22-bookworm-slim
RUN npm install -g bun@1.4.3 && npm cache clean --force
WORKDIR /app
ENV CI=1 WRANGLER_SEND_METRICS=false WRANGLER_SEND_ERROR_REPORTS=false WRANGLER_HIDE_BANNER=true NO_COLOR=1

# Dependencies first, so a code change does not reinstall them.
COPY package.json bun.lock bunfig.toml ./
COPY site/package.json site/
COPY pipeline/package.json pipeline/
COPY workers/api/package.json workers/api/
COPY workers/mcp/package.json workers/mcp/
COPY workers/search/package.json workers/search/
COPY workers/shared/package.json workers/shared/
COPY workers/test-support/package.json workers/test-support/
RUN bun install --frozen-lockfile

# workerd refuses to start without a system CA store, even for a local run.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*

COPY . .
# The site Worker, built for the mock environment (wrangler.jsonc `env.mock`).
RUN cd site && CLOUDFLARE_ENV=mock bun run build

ENTRYPOINT ["node", "/app/infra/local/entrypoint.mjs"]
