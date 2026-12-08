# Connector fixtures

Tests never touch the network (`news-wire/tests/no_network.rs` enforces it). Each file says where it came from.

| File | Origin | Licence |
| --- | --- | --- |
| `bls/CUUR0000SA0.json`, `bls/CES0000000001.json`, `bls/LNS14000000.json` | **Recorded** 16 Nov 2026 from `https://api.bls.gov/publicAPI/v1/timeseries/data/<id>` (v1 needs no key; v2 returns the same shape). Untrimmed. | BLS data, public domain |
| `bls/api-robots.txt` | **Recorded** 16 Nov 2026, `https://api.bls.gov/robots.txt` (`Disallow: /` for every agent) | — |
| `fred/api-robots.txt` | **Recorded** 16 Nov 2026, `https://api.stlouisfed.org/robots.txt` | — |
| `fred/*.json` | **Synthetic**: shaped like the FRED API responses (`series`, `series/observations`, `series/vintagedates`, `release/dates`); values are made up. Recording needs `FRED_API_KEY`. | — |
| `sec/*.json`, `sec/primary-8k.htm` | **Synthetic**: shaped like `submissions` and `api/xbrl/companyfacts` for CIK 320193; accession numbers and FY2026 values are made up. Recording needs `NEWS_CONTACT_EMAIL` (SEC requires a contact in the User-Agent). | — |

**Second batch (#12), recorded 18 Nov 2026** (the sources need no key and no contact e-mail; each file is the response to the exact request the connector builds, trimmed where noted):

| Files | Origin | Licence / note |
| --- | --- | --- |
| `ecb/FM.MRR-*.json`, `ecb/EXR.USD-history.json` | `data-api.ecb.europa.eu/service/data/…?lastNObservations=1\|12&format=jsondata` | ECB; terms not confirmed (registry: redistribution false) |
| `ecb/FM.DFR-*.json` | **Recorded** 7 Dec 2026, `data-api.ecb.europa.eu/service/data/FM/B.U2.EUR.4F.KR.DFR.LEV?lastNObservations=1\|12&format=jsondata` (deposit facility, "date of changes"). Untrimmed. | ECB, as `ecb` above (same registry entry) |
| `oecd/CPI.USA-*.json` | `sdmx.oecd.org/public/rest/data/…?lastNObservations=1\|12` | OECD; terms not confirmed |
| `abs/CPI.AUS-*.json` | `data.api.abs.gov.au/rest/data/CPI/1.10001.10.50.Q?lastNObservations=1\|8` (SDMX-JSON 2.0) | ABS, CC BY 4.0 |
| `eurostat/HICP.EA-*.json` | `…/eurostat/api/dissemination/statistics/1.0/data/prc_hicp_manr?geo=EA&coicop=CP00&lastTimePeriod=1\|12` | Eurostat, CC BY 4.0 |
| `worldbank/GDP.USA-*.json` | `api.worldbank.org/v2/country/USA/indicator/NY.GDP.MKTP.CD?format=json&mrv=1\|5` | World Bank, CC BY 4.0 |
| `ons/dataset-cpih01.json`, `ons/observations-cpih01.json` | `api.beta.ons.gov.uk/v1/datasets/cpih01` and its version 67 observations, trimmed to 8 of 457 | OGL v3.0 |
| `nasa/search-artemis.json` (3 of 20 hits), `nasa/item-*.json` | `images-api.nasa.gov/search?q=artemis…` and `?nasa_id=…` | NASA media guidelines |
| `openalex/list-field20.json` (3 of 25), `openalex/work-W7234566083.json` | `api.openalex.org/works…`, recorded without a key (OpenAlex answers keyless requests from a small shared daily budget; the Stringer adds a free key, `OPENALEX_API_KEY`, and ships disabled) | CC0 metadata |
| `crossref/list.json` (3 of 25), `crossref/work-10.1007_s00408-021-00426-w.json` (reference list removed) | `api.crossref.org/works…` | CC0 metadata |
| `arxiv/list-econ.xml` (3 of the records), `arxiv/record-2112.14514.xml` | `oaipmh.arxiv.org/oai?verb=ListRecords\|GetRecord…` | CC0 metadata |
| `centralbank/*-feed.xml` | Fed `press_monetary.xml`, ECB `rss/press.html`, BoE `rss/news`, BoC press-release feed, RBA media-release feed | Publishers' terms; used for tests only |
| `centralbank/{fed,boe}-statement-*.html` | The 28 Oct 2026 FOMC statement and the November 2026 MPC summary, cut to the first 8 000 bytes | Publishers' terms; used for tests only |
| `centralbank/boc-statement-20261028.html` | The 28 Oct 2026 Bank of Canada interest rate announcement, `https://www.bankofcanada.ca/2026/10/fad-press-release-2026-10-28/`, re-recorded 28 Nov 2026, untrimmed (the `news-story` fixture page quotes it). Git stores it with LF line endings. | Bank of Canada terms of use (https://www.bankofcanada.ca/terms/): free to use, copy, distribute and transmit with attribution |
| `centralbank/ecb-decisions-20261029.html`, `centralbank/ecb-decisions-20260910.html` | **Recorded** 8 Dec 2026, the ECB's "Monetary policy decisions" press releases of 29 October 2026 (a hold, `https://www.ecb.europa.eu/press/pr/date/2026/html/ecb.mp261029~9a493adf17.en.html`) and 10 September 2026 (a rise, `…/ecb.mp260910~314e508016.en.html`), trimmed to a minimal `<head>` with the page's `<title>` and the page's `<main>` element untouched (the rest is site chrome and scripts). The `cb-ecb` Stringer keeps each one's first sentence as its lead (Fixer's hold signal, ADR 0018) | ECB: "Reproduction is permitted provided that the source is acknowledged" (the page's own notice) |
| `boc-valet/B114039-probe.json`, `boc-valet/B114039-history.json` | **Recorded** 28 Nov 2026, `https://www.bankofcanada.ca/valet/observations/B114039/json?recent=1\|12`, untrimmed (the `policy-decision` fixture page uses the history) | Bank of Canada terms of use (the response's own `terms.url`): free to use, copy, distribute and transmit with attribution |
| `boe-bank-rate/bank-rate.html` | **Recorded** 3 Dec 2026, `https://www.bankofengland.co.uk/boeapps/database/Bank-Rate.asp` (the IADB CSV for `IUDBEDR` is disallowed by the Bank's robots.txt, so the page is the source), trimmed to the title and the stats table (all rows, 1975 onward; the rest is site chrome and scripts) | Bank of England legal page: Database data is copyright the Bank, reproduction subject to the UK Open Government Licence |
| `fred/series-DFEDTAR*.json`, `fred/observations-DFEDTAR*.json` | **Synthetic**: shaped like the FRED `series` and `series/observations` responses for the Fed target range (`DFEDTARU`, `DFEDTARL`, daily, Percent); four days around a made-up cut on 29 October 2026, one `.`; values made up. Recording needs `FRED_API_KEY`. | — |
| `bea/NIPA.T10101-*.json` | **Synthetic**: shaped like the BEA NIPA `GetData` response; every value is made up. Recording needs `BEA_API_KEY`. | BEA is **disabled** until recorded |

Awkward real cases in the second batch: the ECB main refinancing rate is published only when it changes (irregular dates, a 12-month gap between 2025-06-11 and 2026-06-17); the ECB's EXR unit is "US dollar", not in the unit vocabulary (`needs_human`); OECD US CPI has no October 2025 observation; Eurostat writes `2.0` and the trailing zero is kept; the ONS dataset is frozen after January 2026; OpenAlex returns works dated in 2027 (the cursor must not follow them); NASA images with third-party or no credit (edited copy, made inside the test) are never re-hosted.

Awkward cases covered: BLS October 2025 missing (`-`, footnote `X`, the 2025 lapse in appropriations); BLS preliminary values (footnote `P`); a BLS revision (an edited copy of the recorded CES response, made inside the test); a FRED revision (two vintages of August 2026) and a missing month (`.`); an SEC restatement (FY2025 net income as filed and as restated in the FY2026 10-K); Apple's 52/53-week fiscal year ending in late September; a year-to-date fact that must not get a quarter label; an unknown XBRL unit (`USD/Contract`).

To replace the synthetic files with recorded ones (Karthik, once the key and contact are in `.env`):

```sh
curl -A "News/0.0.1 (+https://news.karthik.nz/data) $NEWS_CONTACT_EMAIL" https://data.sec.gov/submissions/CIK0000320193.json
curl -A "News/0.0.1 (+https://news.karthik.nz/data) $NEWS_CONTACT_EMAIL" https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json   # trim to the tested concepts
curl "https://api.stlouisfed.org/fred/series/observations?series_id=CPIAUCSL&realtime_start=1776-07-04&realtime_end=9999-12-31&observation_start=2024-11-13&file_type=json&api_key=$FRED_API_KEY"
```

Then update the expected values in `tests/stringers.rs` and `news-wire/tests/pipeline.rs`.

**SEC EDGAR is disabled** (`enabled = false` in `data/sources/sec-edgar.toml`) until both are done: the `sec/` fixtures are recorded as above, and `NEWS_CONTACT_EMAIL` is set in `.env`. Without the e-mail the Runner refuses every SEC request as `bug`, which would put each SEC job on the dead list. `news sources sync` only sets `enabled` on insert, so after recording, enable it explicitly.

**Document parsers (#12), 23 Nov 2026** (`docparse/`; Docling and Tesseract are not installed on the build machine, so these are **hand-written to each tool's documented output format**, not recorded):

| File | What it is |
| --- | --- |
| `docparse/docling-cpi-table.json` | A `DoclingDocument` (schema 1.2.0) export of an imagined two-page BLS-style CPI table: page header in `furniture`, a section header, a paragraph, a table (caption, footnote, a row-spanning source cell, a "(P)" preliminary marker), a list group on page 2 and a picture. The index values (333.952 to 337.511) are the real ones in `bls/CUUR0000SA0.json` (BLS, public domain); the page layout and bounding boxes are invented. **Synthetic layout.** |
| `docparse/tesseract-cpi.tsv` | The `tesseract <image> out tsv` output (header and 12 tab-separated columns, levels 1-5, empty-text structural rows, a `-1` confidence word) for a scanned part of the same page. Words and values are the same real BLS figures; positions and confidences are invented. **Synthetic.** |

To re-record with the real tools (on the laptop; the PDF must be a public-domain or otherwise licensed document):

```sh
# Docling (pool `docling`, container with --network none and a read-only mount):
docling page.pdf --to json --output out/            # writes out/page.json
# Tesseract (scanned page rendered to PNG at 300 dpi):
tesseract page.png out tsv                           # writes out.tsv
```

Trim to what the tests need, then update the expected text in `tests/docparse.rs`. If Docling's `version` moves past 1.x, the parser refuses it (`Shape`) until its walk is checked against the new schema.
