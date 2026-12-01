-- Board's `sources.list` (#151 post-merge review). It looks up, per source, the newest failed
-- source.discover / doc.fetch job and the latest successful fetch. Without these two indexes each
-- lookup walks `jobs` / `fetch_state` whole (11.7 s on 20 sources and 300k jobs; 1.4 ms with them).
-- The partial predicate must stay the one in `news-service/src/overview.rs`, or the planner skips the index.
create index if not exists jobs_source_errors
  on jobs ((args->>'source_id'), job_id)
  where kind in ('source.discover', 'doc.fetch') and jsonb_array_length(errors) > 0;

create index if not exists fetch_state_source on fetch_state (source_id, last_fetched);
