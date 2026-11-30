-- Errata (#21; Bureau §8.10): reader error reports pulled from the api's report store (GET /v1/reports).
-- Never the reader's e-mail (Bureau §11 "Personal data"): the pull drops it before anything is stored, and
-- there is no column for it. `text` and `location` are untrusted reader input: data only.
--
-- status: `new` (pulled), `spam` (A9 set it aside; never gated, never resolved), `open` (triaged, waiting for
-- or after its gate), `dismissed` (rejected in Board or `news corrections resolve --action dismiss`),
-- `corrected` (the page was republished with the correction note; `page_version` is that version).
create table if not exists error_reports (
  report_id    text primary key check (report_id ~ '^r_[0-9a-f]{32}$'),
  page_id      text not null,
  page_path    text not null,
  reader_kind  text not null check (reader_kind in ('figure', 'wording', 'link', 'image', 'other')),
  text         text not null check (char_length(text) between 1 and 2000),
  location     text check (char_length(location) between 1 and 200),
  lang         text not null,
  received_at  timestamptz not null,
  pulled_at    timestamptz not null,
  status       text not null default 'new' check (status in ('new', 'spam', 'open', 'dismissed', 'corrected')),
  triage       jsonb,
  evidence     jsonb,
  resolved_at  timestamptz,
  page_version int,
  run_id       uuid
);
create index if not exists error_reports_waiting on error_reports (received_at) where status in ('new', 'open');
create index if not exists error_reports_page on error_reports (page_id);
