# WP-277 measurement branch notes

This file belongs to the measurement branch only. The branch never lands.

## Must reach main on its own

- **`Offers::withhold` (commit e904711f2b).** This fix is not specific to
  forced proposals. When the publication gate freezes a reader
  (`verify_rejected` or `no_pre_image`), the judge drops that reader from its
  readers, its sites and its shards. Without the fix, the judge builds an
  alternative for a reader with no checked map shard and crashes with "a judge
  alternative has no checked map shard". After the experiment, send it to main
  as its own small PR, together with its unit test
  `judge_sites::tests::a_withheld_reader_neither_reads_nor_offers`.

## Switch-only reporting on this branch

These additions apply only under `SLIP_FORCE_PROPOSE`:

- per-site outcomes (`forced.sites[].outcome` / `blamed_by`, `site_outcomes`);
- the gate's `overlay`;
- the rejected readers' audit fields (`shard`, `message`, `error_points`,
  `findings`).

`cargo xtask shard-dump` and `Shard::audit_json` are read-only tools. Whether
they go to main is a separate decision.

## Error 0 and the undo ladder

Kiln is pinned at the diagnostic attribution records: every diagnostic
record carries its caret's provenance (`caret.loc`, `caret.spelling`,
`caret.expansions`).

- **The index.** Each error point carries its index, its position among the
  parse's errors in emission order, counted before any caret is dropped. The
  verify sidecar carries the index and the spelling in a trailer after the
  diagnostics. An older sidecar has no trailer: its points have no index
  (unknown) and their spelling is their caret.
- **Blame by error 0 only.** Under forcing the gate blames by error 0's place
  only. It looks first at where the token is spelled (a macro body's
  `#define`), then at the caret (the expansion). Later errors never blame,
  and the file fallback (J2) and the ordinary repair do not read them either.
  Blame by findings is unchanged. Without forcing the gate reads every
  written caret, as before. The judge and D-1 read written carets only, as
  before.
- **Error 0 with no place** (no index, or a caret with no file place) blames
  nothing by points. The reader is recorded as `first_error_unplaced`.
- **The undo ladder, per site** (keyed by path, lo and hi; every reader of
  the site sees the same rung):
  - **Step 1.** A refuted candidate keeps its reference as written, with no
    pins.
  - **Step 2.** Refuted again, the site is planned as without forcing: its
    own refusal, with its own pins. A pair or a site kept as written goes
    straight to step 2.
  - **Step 3.** Blamed again at step 2, the reader gets the gate's ordinary
    repair, by error 0's caret.
- **How the ladder reaches the planner.** The coordinator sets the ladder in
  its own process before each round's plan. The map workers read it from
  `--migrate-force-ladder`.
- **A reader no site takes.** Its forced sites step down together to step 2:
  by file (J2) when error 0 is placed, as `collateral_reverted` when it is
  not. The reader is frozen only when nothing is left to revert.
- **Invariant.** A forced run in which every site is at step 2 plans as the
  unforced run. `force::rung` gives a ladder site at step 2 the same answer
  as a site listed in `SLIP_FORCE_REFUTED` and as the switch off: every
  forcing point (requalify claims, directive pairs, the reducer's sites)
  reads only that rung. The test `wp277_every_site_at_step_2_plans_as_unforced`
  lists every forced site as refuted and compares the final patch and the
  stayers pinned by class with the unforced run.
- **Mismatch messages.** A `mismatch` reader's message is its first finding:
  its kind and its key.
- **Census.** In the judged-rejected path the census reads the judge's
  winner, the set the verdicts and repairs read. Every forced site gets an
  outcome; `no_verdict`, `refuted_unrepaired` or `unchecked` are used where
  neither the gate nor confirmation gave one.
- **Summary.** Each round and the total carry:
  - `ladder` (sites at step 1, step 2 and step 3);
  - `site_outcomes.collateral_reverted`;
  - `frozen_readers` (each with its reason);
  - `readers_blamed_from_first_error` and `readers_first_error_unplaced`.

  Each rejected reader carries `first_error` (its place and message) and
  `blamed_from` (`first_error`, `finding`, `file` or `none`), plus
  `unattributed` and `frozen`.
