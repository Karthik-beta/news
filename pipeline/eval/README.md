# pipeline/eval

The golden sets Critic runs (Bureau Design §9.1, §8.11). `news eval run <suite>` checks them; `news eval run <suite> --prompt-version <v>` scores that version's stored outputs; `news eval report e<N>` prints a run back.

| Set | Suite | Step | Cases | Target | Contents |
| --- | --- | --- | --- | --- | --- |
| `g1` | writer | A1 | 16 | 35 | The six recorded Fixer golden briefs (`cli/crates/news-fixer/tests/golden/`), plus injection and missing-data variants of them |
| `g2` | classify | A3 | 106 | 200 | Every distinct recorded item in the connector and Taster fixtures, with labels drafted by Opus (`labelled_by: opus-draft`) for Karthik to confirm |
| `g3` | storymatch | A4 | 0 | 200 | Pairs of a candidate and a story either side of Taster's join threshold (candidates without an event key, stories in detection's 72 h window, and the story a candidate was joined to against its centroid without it), drafted from the stored embeddings and labelled same or different by Karthik in Board (`label.by` is `karthik`; nothing is written by hand) |
| `g5` | curator | A8 | 4 | 4 | Busy week, quiet week, one region dominating, withdrawn lead, assembled from recorded titles |
| `g6` | spotcheck | A7 | 52 | 50 | Pages written in ref tokens over G1 briefs, each with one seeded fault, and 11 clean controls |

## Layout

- `schemas/`: JSON Schemas for `set.json`, each set's cases and the stored outputs. CI checks every case on load (`news-critic` tests); a G1 brief must also validate against `contracts/cli/ai/brief.v1.schema.json`.
- `<set>/set.json`: the manifest, with the suite, the step, the target case count and the starting metric targets.
- `<set>/cases/<id>.json`: one case per file, named by its id. Every case has `provenance`: the recorded file it comes from and the edit made, if any.
- `g3/cases/<id>.json`: written only by `news eval export`, from Karthik's labels in the database. Its `set.json` `version` rises when exported cases change from ones already there. A case holds ids (candidate, source, story), the cosine, whether they share an entity and the label, and never the outlet's titles or text: the repository is public, so that text stays in PostgreSQL, where Board reads it.
- `<set>/outputs/<prompt_version>.jsonl`: recorded AI outputs for a version, one case per line (`schemas/output.schema.json`). Only Audit writes them; they are never hand-written.

## Rules

- **No typed values.** Every value a page would show comes from a recorded file. G6 pages are written with ref tokens (`{dp_…}`, `{dv_…}`, `{pd_…}`); code fills them from the G1 brief as recorded and refuses any digit outside a token.
- **Versioning.** Changing a set's cases or targets bumps `version` in its `set.json`, so reports from different versions are never compared as if they were the same set.
- **Labels.** Labels Opus drafted say so (`opus-draft`). Karthik confirms them by changing the label to `karthik`; the report counts every case either way.

## Metrics

All are computed by code (`cli/crates/news-critic/src/metrics.rs`). A case with no output, or an output of the wrong shape, counts as failed.

| Suite | Metrics |
| --- | --- |
| writer | `valid_first_try`, `valid_after_repair`, `c4_c5_after_repair` (count), `tokens_per_page`, from the job's `ai_calls` rows |
| classify | `page_type_accuracy`, `region_accuracy`, `category_f1` (micro) |
| curator | `check_pass_rate` (the `news home check` rules), `excluded_violations`, `mean_categories`, `mean_regions` |
| storymatch | `pairs_same`, `pairs_different` (counts), `join_threshold` (the lowest cosine whose join precision meets the target, from the labels), `join_precision` and `join_recall` at the live threshold (`data/seeds/taster-v1.toml`). A pair is joined when its cosine reaches the threshold and the two share an entity |
| spotcheck | `a7_recall` (an issue whose quoted text overlaps the seeded fault), `a7_kind_match`, `false_flag_rate` (issues pointing at no seeded fault), `control_flag_rate` |

## Audit and promotion

The Audit preset (Bureau §8.11, `cli/crates/news-critic/src/audit.rs`) runs on stored outputs: `load` checks the suite's sets; `metrics` finds the candidate's stored outputs; `candidate` is skipped when all are stored; when the writer suite's (G1) are missing it makes them, one Ghost `ai.write` job per case with the candidate's prefix from `work/prefix/<prompt_version>/<page_type>.md`, and writes the calls to `g1/outputs/<prompt_version>.jsonl` (any other missing set still fails the run); `judges` (writer and spotcheck suites) asks each A12 judge (`skills/news-judge`, one Ghost `ai.judge` job per item and failure mode) about every G1 output of the candidate and every G6 page that A12's current model has not judged, the accept sink writes each checked verdict to `judge_verdicts`, and a reply that is not a verdict fails the step; each judge's pass count and its agreement with Karthik's labels ("no labels yet" until he labels) go into the report and the promote gate's summary, advisory: no metric or regression rests on a judge until its rates are recorded in `judges.md`; `report` scores the outputs, keeps the `eval_runs` row with the run, and compares each set with the live version of its step, flagging a metric that moved the wrong way for its target. After the `promote` approval in Board, the `promote` step writes `prompt_promotions` in its authorised transaction; the latest row per step (A1, A3, A7, A8) is the live version. `news eval promote` from a terminal is always `gated`.

## Gaps

- G1 has 16 of 35 briefs: the recorded fixtures give one brief per page type and none for explainer. No restatement or negative-value case yet, because no recorded fact has one.
- G2 has 106 of 200 items, which is every distinct recorded item. More need recorded sources (and earnings items, which it has none of).
- G3 has no cases until Karthik labels pairs: `news eval draft` drafts them, Board's Labelling screen takes his labels, `news eval export` writes `g3/`. Once 200 labelled pairs are exported, the CI test `the_live_join_threshold_matches_the_labelled_pairs` (`news-critic`, `g3.rs`) fails until `join` in `data/seeds/taster-v1.toml` reaches join precision ≥ 0.97 and sits within 0.01 above the threshold the labels imply; it prints the recall. G7 (entities) is still to label.
- The A12 judges have no rates yet: `judges.md` has Karthik's label counts (Board's Labelling screen, then `news eval export`), and gets rates once he has labelled items Audit's `judges` step has judged. Fresh candidate calls for the classify, curator and spotcheck suites are not built either.
