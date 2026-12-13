# Judge the M1 measurement image

The probe merges Slip main `e52715749` with the measured paired-route and
ODR-use stack `29ec4e162`, at main's Kiln pin `9ab0b8f27`. The shipping
ODR-use head conflicts with the paired-route branch, so this experiment uses
the already measured stack. Compare against the same stack with both
switches unset.

```sh
SLIP_CF_FORCE=1 cargo xtask corpus target run lib-support-slice --keep
SLIP_CF_FORCE=1 SLIP_CF_TARGET=tp.dependency-stays \
  cargo xtask corpus target run tp.dependency-stays --keep
```

Keep the registry ownership and default eight migration rounds. If the
slice finishes under 60% movers, repeat in a fresh store with
`SLIP_CF_FORCE=1 SLIP_CF_FORCE_MACRO=1`. The macro switch can also run
independently. Use separate stores for each switch configuration.

- F1 admits the computed path after any `admit_moved` refusal. Existing
  placement, macro landing and token splice checks still run.
- F2 keeps an uncertified declarator at its original site and suppresses its
  pin and unpair action.
- F3 reroots a written name on Kiln's recorded qualifier chain and preserves
  the unbound anchor's exact bytes. `Piece::Dependent` requires a changed
  identifier and is incompatible with insertion edits. The unchanged anchor
  is literal text and the existing dependent digests still run.
- F4 keeps divergent range replacements. The B2 flag also keeps pure
  `rebuilt` refusals.
- F5 keeps surviving pure `macro_body` and `directive_visibility_unknown`
  refusals, including directive insertions. Independent fold and planning
  rules still apply.

Local Clang 19 and strict verify accepted the F1 image with two forced sites
and all three F3 images with one forced site each. The F1 control moved one of four
entities with two pins. The forced image moved three with zero pins. The F3
controls refused the dependent call as `anchor_unnamed`. Rerooting to `acme::pick(n)`
moved the only entity in one round with zero pins, both with and without a
caller instantiation. A rooted nested qualifier also verified after
`::legacy::detail::pick(n)` became `::acme::detail::pick(n)`. In the F2 control,
Clang rejected the forced Keep at
`detail::Big` as ambiguous. The exact overlay mapped that diagnostic to the
single audited F2 range, showing that the judge and site attribution still
catch a rejected candidate.

## Hand refuted sites back to the planner

Set `SLIP_CF_UNFORCE_SITES` to a UTF-8 TSV with one absolute physical path,
start byte, and end byte per row. The planner matches the exact half-open
pre-image range in each round. At a matched range it uses the ordinary
rules, including their refusals and pins. A zero-width range selects an
insertion. Other sites still use the enabled force rules.

The slice's first judge pass refuted five F2 sites. Expand the tracked ranges
against the physical source checkout and rerun from a fresh store.

```sh
llvm_source=$(cd "$llvm_source" && pwd -P)
awk -v root="$llvm_source" 'BEGIN { FS=OFS="\t" } { print root "/" $1,$2,$3 }' \
  probes/188-m1/slice-f2-refuted.tsv > /tmp/m188-unforce.tsv
SLIP_CF_FORCE=1 SLIP_CF_UNFORCE_SITES=/tmp/m188-unforce.tsv \
  cargo xtask corpus target run lib-support-slice --keep
```

In a forced measurement, an edited unit can retain site refusals and then
fail its Clang check. Record the Clang rejection in the result and keep the
refusal reasons in the migration summary. A Clang rejection that verify
accepts still counts as wrong.

## Attribute the judged image

Run this after the Fable direction decision's step 1. It reads the final
accepted edit set and the judged corpus result. It counts distinct original
physical ranges by force class, then finds which ranges intersect a reported
rejection. Repeated reports across observers count once. A physical range
with multiple class labels counts once in the total and once under each of
its labels.

```sh
python3 probes/188-m1/attribute.py "$kept_run" \
  --result "$corpus_result_json" --slip "$same_slip_binary" \
  --pre-from-source > m1-attribution.json

PYTHONDONTWRITEBYTECODE=1 python3 probes/188-m1/test_attribute.py
```

Use `--pre-from-source` while the exact measured pre-image is still checked
out. For a relocated copy of the evidence, `--path-map FROM=TO` substitutes
an explicit path prefix at a component boundary. Repeat it for source,
result or published path prefixes that denote the same physical files. For
example, xtask may shorten a Clang diagnostic's path to
`llvm/include/llvm/Support/MathExtras.h`. Map `llvm` to the exact source
tree's `llvm` directory before using those coordinates.

## Kept inputs

- The corpus result JSON printed by xtask on its `result` line records one
  outcome per observer, the judge totals and the Clang first-error line
  in `cause` for `clang_rejected` and `wrong`. Keep the full result JSON,
  including its `units` and `rounds` arrays.
- The kept run's `summary.json` and `rounds/round-N.json` identify the
  accepted edit set. Its `forced_sites` array enumerates
  `{"path": "...", "lo": 10, "hi": 20, "class": "f1.admit_moved"}`. An empty
  array is an observed zero. A kept EDTS can supply the records directly
  from its located `probe m1 f1.*` through `probe m1 f5.*` reports. A run
  with neither kind of instrumentation produces an input error. A run
  with no overlay produces `no_accepted_overlay` and returns its rounds
  and judge totals.
- Keep `migrate-store/overlays/<overlay>.ovly` and the original and applied
  source bytes. The overlay names each blob under `migrate-store/blobs/`
  or `verify-store/blobs/`. Original bytes may come from the exact frozen
  checkout if the store did not record them. To send just the geometry,
  save `slip dump <overlay>.ovly` as JSON and pass `--overlay-dump`.
- Keep `verify-report.json` and, for each rejected observer, its
  `verify-store/shards/<report.plan>/verify.<report.round>/<observer>.shard`.
  Already dumped copies can be passed via `--shard-dumps`, named
  `<observer>.json` or `<observer>.json.gz`. The script checks the verifier's
  overlay and declared ids. A folded report can supply an ordinary finding
  location only when it comes from one observer and that observer's main
  file identifies it uniquely. In a multi-observer group the displayed
  finding and the reported first observer can come from different parses.
  Keep high `--findings` and `--locate` limits during the measurement or
  extract another report on the same image when the kept one truncates
  relevant locations.
- For a rejected Clang observer, the strongest input is a physical
  post-image range obtained from the diagnostic. Pass
  `--clang-diagnostics FILE` with an accepted overlay id and this shape:

```json
{
  "overlay": "<accepted overlay id>",
  "units": [
    {
      "observer": "<full observer id>",
      "diagnostics": [
        {"path": "/physical/source.h", "lo": 517, "hi": 523, "message": "diagnostic text"}
      ]
    }
  ]
}
```

An empty diagnostic list explicitly records missing physical evidence for
that observer. Use `--clang-text-is-physical` only after checking that the
reported file and coordinates denote physical source bytes. The script
still declines textual locations if the run inserted line directives or
the cited file contains one. The run itself retains the first error
string. Capture full diagnostics when repeating a rejected observer on
the same kept overlay. Published historical run branches generally have
the compressed result and reports but omit native shards, overlay spans
and blobs. Collect those from the kept run for higher coverage.

## Confidence

`direct_geometry` records the exact path, offset or range, original forced
range and projection method. The projection uses OVLY's applied edit
spans and shifts verified unchanged gaps. A forced range can cover a
complete replacement, but geometry cannot place a subrange inside a
larger replacement. The script credits a finding or diagnostic only
when it intersects one distinct forced range. Findings confined to
indeterminate comparisons are excluded. The count is a lower bound on
located associations. An association is evidence of co-location with the
rejection, and further inspection can establish causation.

Use `unattributed_observers` for the unexplained-unit count. It retains
the observer's outcome, original cause and the reason evidence was
unusable, including missing locations and ambiguous overlaps. The
standalone tier counts come from the corpus result. A `broken` or
`indeterminate` result is reported there outside the rejected observer
set. Round 1's refusal classes and the final mover and pin counts come
from the recorded rounds.
