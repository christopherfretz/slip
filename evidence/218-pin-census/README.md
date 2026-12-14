# WP-218 lookup refusal replay

This probe replays the Map workers that emitted `spell_rejected: admit_image_lookup_failed` on candidate first-adopted final S6 pin sites. It prints the typed Kiln error where the namespace image admission fails, plus the written-reference route records. Map outcomes, inputs, edits and pins must match their original shards. Each replay uses a reserved Map round, so supply a scratch copy of the kept run and use the original `KILN_RESOURCE_DIR` and compilation inputs.

Run from the probe worktree with its pinned Kiln initialized and a fresh or probe-specific `CARGO_TARGET_DIR`.

```sh
KILN_RESOURCE_DIR=/original/resource \
CARGO_TARGET_DIR=/scratch/wp218-target \
  bash evidence/218-pin-census/replay.sh /scratch/kept-run-copy /scratch/wp218-out 6
```

Publish `key-sites.tsv`, `site-coverage.tsv`, `replay.tsv` and the per-round `*.trace` and `*.judge` files. The candidate join includes raw notes at sites that may have been deferred by the judge. The first-adopted pure counts in `summary.json` remain the census denominator.

Trace columns in order are `wp218`, path, start byte, end byte, typed error, softened lookup category, culprit declaration and location, probed namespace path, reference role, tier, flags, extra flags, qualifier count, operator and routes.

For a fresh exact-cohort capture, set `SLIP_PROBE_WP218_ADMIT=1` on the normal SupportTests target run as well. Include `migrate-store/wp218-adopted.*.tsv` from that run. Those files record the effective key classes and judge-deferred ranges when the coordinator adopts pins. `census` uses them if present. With the replay output and a captured roster, produce one row per key and a count by typed signature using `python3 evidence/218-pin-census/aggregate.py ROSTER REPLAY_DIR OUTPUT`.

## Reconstruct the archived cohorts

Compile `ledger-geometry.rs` like `census.rs`, with only the `slip_model` extern. The geometry reader opens the archived `summary.json`, `migrate-store/edits` and no input C++ files. A fresh corpus run is unnecessary for the cohort membership.

```sh
wp218-ledger-geometry KEPT_RUN > geometry.tsv
python3 evidence/218-pin-census/resolve-ledger.py KEPT_RUN geometry.tsv RESOLVED
python3 evidence/218-pin-census/aggregate.py \
  RESOLVED/key-sites.tsv REPLAY_DIR OUT --require-covered-keys
```

The rosters reproduce the archived exact key classes. Both have 18 keys whose individual active site is not uniquely determined from the archived aggregates. For those keys the roster lists each feasible site. The typed join preserves all observed signatures there. The roster uses original absolute paths to join the hub's trace positions.

Pull original per-site observer membership without re-running Kiln by
invoking the census binary with just the kept run and an output directory.
Pass the resulting `site-observers.tsv` to `aggregate.py --site-observers`
if the typed replay predates that output. The join then uses only observers
whose original shard carried the census refusal at the same round and
physical range. This excludes incidental trace lines at the same range from
workers replayed for another site.

The typed replay at `360ad38ee` emits `wp218` lines, `key-sites.tsv`,
`site-coverage.tsv`, and the checked observer/round rows. Its output joins
to both historical rosters. It does not query an exact split session.
At `153814a8a`, set `SLIP_PROBE_WP218_PROJECTION=1` to add
`wp218_projection` lines and use `projection.py` for the common spelling
check. That head also emits `site-observers.tsv` without another command.
At `85e16f58b`, a separate `wp218_session_unavailable` line names the gate
when the session builder returns no session. Existing rows retain their
format. A projection result from `153814a8a` supports spelling and
no-session counts without the additional gate breakdown.
