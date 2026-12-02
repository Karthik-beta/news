-- Run as the news user by scripts/clickhouse-setup.ts (one statement per request). Idempotent.
-- Which deployment wrote a row: `live`, or `local` for the mock deployment (infra/local). Rows written before this
-- column existed, and by a process with no NEWS_DEPLOYMENT, are `live`. The CLI adds the value to every row it inserts
-- (news-telemetry); OTel spans carry it as the resource attribute deployment.environment instead.
ALTER TABLE news.events        ADD COLUMN IF NOT EXISTS deployment LowCardinality(String) DEFAULT 'live';
ALTER TABLE news.ai_calls      ADD COLUMN IF NOT EXISTS deployment LowCardinality(String) DEFAULT 'live';
ALTER TABLE news.fetches       ADD COLUMN IF NOT EXISTS deployment LowCardinality(String) DEFAULT 'live';
ALTER TABLE news.scores        ADD COLUMN IF NOT EXISTS deployment LowCardinality(String) DEFAULT 'live';
ALTER TABLE news.check_results ADD COLUMN IF NOT EXISTS deployment LowCardinality(String) DEFAULT 'live';
