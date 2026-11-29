-- Wire (#9 review). The worker runs claimed jobs at once, so two passes could both find no candidate
-- and both insert it. One row per source, URL and event key: drop the duplicates already stored
-- (keeping the first), then let the index refuse the next one (the Ledger inserts `on conflict do
-- nothing`).
delete from candidates c
 using candidates k
 where k.source_id = c.source_id
   and k.url = c.url
   and coalesce(k.event_key, '') = coalesce(c.event_key, '')
   and k.cand_id < c.cand_id;

create unique index if not exists candidates_source_url_event
  on candidates (source_id, url, coalesce(event_key, ''));
