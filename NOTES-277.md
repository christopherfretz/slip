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
