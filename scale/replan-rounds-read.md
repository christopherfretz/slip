# Why a judged pass plans again before its first judgment

Read at `e586ec7b878b`; nothing was built or run. Paths are under
`crates/slip_cli/src/` unless they start with `crates/`. READ = I read the code that
does it. INFERRED = my conclusion. NOT CHECKED = open.

**Short answer.** Two rules make extra rounds, and neither is needed to judge. Rule 1
(a specialization's name that nothing writes) is no list item, so it costs a round in
every pass, the publishing one included. Rule 2 (an opening that the planner refused)
is already a list item. Recommended first unit: re-plan only the units whose plan can
change (cure A, plan step only), after a cheap measurement on the store that exists.

## 1. What makes the pass plan again

The loop is `migrate_run.rs` 814-1763. Each turn does (READ): fold (or the fold already
made, `refolded`, 853-860); `basis.N`, `stay-explain.N`, `frozen-explain.N` in the store
root (1022-1032); up to four placement maps (`migrate_run/placement.rs::prepare`
970-1073: discover all, check all, rediscover some, recheck all); the plan step for
**all** units (`run_plan_map` 4180-4252, called at 1071); reading of all shards. No
step asks whether a unit's plan can differ. A re-planned round writes no round record:
`write_round_record` is called only at 949, 1731, 2309, 2462, 2692 (READ).

**Rule 1: name not written.** 1278-1307, `migrate_run/census.rs::Unwritten` 61-102 (READ).
- Fires if a moving explicit or partial specialization is declared at a written name and
  no claim (edit or refusal) or insertion of any reader has it as subject, and no macro
  body that the ladders can edit writes it. Movers that its text writes count too.
- Before the first search the keys go straight into `pins.adopted` (1296-1299), then
  `continue`. `Trace::hold_names` is used only after a search began (1291), so
  `REPORT.md`'s "treated the same way (`hold_names`)" is not exact.
- It leaves the turn before `reduce`, so rule 2 is not looked at in that turn. The two
  rules therefore cost separate rounds even when one plan shows both.

**Rule 2: opening not written.** `migrate_run/sweep/unwritten.rs::keep_unwritten` 163-271,
called at `sweep/control.rs` 203-206 (READ).
- Fires if the first edit set leaves an opening unchanged, the planner refused that
  opening, and it holds a mover with **another** opening that is written (`held` 277-302).
- Two steps: the first time only the movers named in the refusal stay (if they are not
  all, and all are split); if it is refused again, all split movers. So one opening can
  cost two rounds, and a new stayer can get another opening refused. The bound in
  `spec/landed/migrate/WP-726.md` is one new plan per mover.
- The plain map runs between plan 1 and the re-plan (once per run), and `reduce` ran.
- The fold for the next turn is made here and reused. Placements and plan: all units.

**Three plan rounds therefore mean** 1+1, 1+2, 2+1 or 2+2 of these (INFERRED); section 5
tells which. **Not causes before the first judgment**: `back_out` (needs `--back-out`),
look-past plans (after a judgment), `--passes`, the growth and gate rounds after 1764
(INFERRED that a ladder run never reaches these). A refused fold ends the run (READ).

**Stored data that identifies the affected units** (READ):
- Every plan shard has section `consulted`: the basis it was planned under and each basis
  entry it asked for, hits and misses (`crates/slip_model/src/migrate.rs` 4062, 5182-5357).
- `crates/slip_reduce/src/fold.rs::observers_to_remap` (5985) with `changed_basis_entries`
  (5860) returns the units whose entries changed between two bases. It is specified
  (`spec/migrate.md` 6.2) and tested (`crates/slip_reduce/tests/fold.rs` 1001, 2095), but
  **no product code calls it**. `verify_basis_with_prior` (5483) already accepts a shard
  of an older basis under the same condition; the run uses the variant without it.
- **Hole:** `consulted` is not complete for the harness. `plan_unit_with_census`
  (`crates/slip_refactor/src/relocate/harness.rs` 163, 198) makes a second lookup,
  `survey_basis`, for `requalify::survey`, and drops what that one consulted. The
  `.sites` file depends on it. So the function cannot be used as it stands.

## 2. Automatic stay, or a needed planning step?

`research/design-up-front/design.md` (READ):
- 1.1: "`Projection::stay` (the back-out) is not called; `plan_again` remains for 1.3 only."
- 1.2: "Decision: **the tool publishes no stay of its own.** Every entity that does not
  move in a published image is named by a line of the steps file."
- 1.3: "the run may plan again with **provisional stays for declaration collisions
  only**, at most `--look-past N` times (default 2), solely to judge further".
- Unwritten or half-moved names: **not found** in `design.md` or `units.md`.

By these lines both are automatic stays, and neither re-plan is allowed by 1.1.
- **Rule 2** is a list item since WP-980: `keep_unwritten` 242-248 fills `trace.gaps`,
  `sweep/control/conflicts.rs::openings` 1620 makes the items, and `control.rs` 299
  refuses to publish while one exists. The extra rounds only give a cleaner image to
  judge, in a run that cannot publish.
- **Rule 1** is no item. A run can **publish** with that stay and nobody declared it
  (stated as a known limit in `docs/wp/WP-980.md`). That breaks 1.2. Since no `stay`
  line is proposed, the round comes back in every later pass (INFERRED).
- A half-moved name is not published today by rule 2, and would not be under C either,
  since the gap itself blocks publication (READ for the gate).

## 3. Could the stays be known before the first plan? (B)

In general no (INFERRED from the inputs, which are READ):
- rule 2 needs the planner's refusals, with the front end's answer on each cut, and the
  reduced edit set, which says which other openings are written;
- rule 1 needs the subjects of all claims of all readers.
Neither exists after survey and fold.
- The placement `discover` map runs the same claim writers (`harness.rs`
  `discover_round_placements` 241) but throws the claims away. Its refusals could be kept,
  but they are provisional: the final plan may use only cuts that all units closed. So a
  stay from it could be wrong. It would also save only the plan step of that round.

## 4. Cures

Cost of one extra round, in multiples of the first source map (`43c5f9400:wide/profile/REPORT.md`):
discover 1.7 to 2.9, check 0.3, plan step 6.2 to 8.9. The plan step is about three quarters.

**A. Re-plan only affected units.**
- Unaffected if all hold: (a) its consulted entries, with the survey's added, miss
  `changed_basis_entries`; (b) its last map succeeded; (c) the placement answers it can see
  are equal: same allowed names, same withheld files, same "any arms closed" flag, and
  for each key in its own `discover` evidence the same `Closed.arms`, `Closed.observed`
  and groups. (c) is needed because closure is decided over the whole database, so a
  cut in one unit can change what another may use.
- Kept from the last round: `shards/<plan>/map.<N>/<unit>.shard` and the unit's side files
  in `migrate-sites-rN` (`.sites`, `.judge`, `.written`, `.refused`, `.placement`,
  `.hazards`), which are deleted today at 1276.
- Gain: depends on how many units consult the stayed names. A name in a widely read
  header touches most units, and then A gains little. Lists and patches do not change.

**C. No stay, no second round: list the name, judge plan 1.**
- Change: `control.rs` 203 records gaps and goes on; 1285-1307 records a gap instead of a
  pin. No half-moved name is published.
- Snag: proposed `stay` lines come from `FoldOutput::pin_names`, filled only for pinned
  units (`fold.rs` 2049). One extra fold is needed for the text, but no map.
- Risk: `WP-726.md` says of such an image that it "is wrong whatever it does elsewhere".
  Every reader of both openings can fail, which hides other causes and adds secondary ones.
- Cost: the list has only the first link of a chain, and each further link costs a whole
  pass instead of 0.62 of one. With n extra rounds: today 1 + 0.62n, then a publishing pass;
  C n + 1 passes in all. C wins on machine time only for n of 1 or 2, and always adds a
  turn for the person when n is above 1 (arithmetic, INFERRED; assumes the round's stays
  are the only causes).

### Recommendation: A, for the plan step only

It keeps every list and patch as it is, so its proof is byte equality, and the pieces exist.
C changes what the owner sees and can make the list worse.

**Measure first (section 5, facts 5 and 6; no re-run).** If most units' plans really change
between rounds 1 and 2, do not build A. Then take C, with the stays moved behind the first
list as look-past plans (1.3), which needs the owner's word because 1.3 names collisions only.

**The unit** (about two hours if placements stay as they are; my estimate, INFERRED):
1. `harness.rs::plan_unit_with_census`: add `survey_basis`'s consulted keys to the plan's.
2. `migrate_run.rs`: keep the last round's `migrate-sites-rN` until the next plan is read
   (all `continue` paths; also delete it on error).
3. New function beside `run_plan_map`: read the old shards' `consulted`, call
   `changed_basis_entries`, apply (b) and (c). (c) needs a comparison in
   `migrate_run/placement.rs`, so `prepare` must also return each unit's discover keys.
4. Run `run_plan_map` on the affected units. For the rest, copy the side files and publish
   the shard again with the new `round` and `consulted.basis`, which keeps
   `verify_basis_with_surveys` strict and unchanged.
5. Re-plan everything if `--passes` > 1, a base image, the refusal-chain census
   (`requal_chains::enabled`; it reads the basis unrecorded), or a changed fallback or
   bringer-holder set (root extensions 33, 34; `changed_basis_entries` covers these).
6. Note in `run.log`: `plan N: k of n units planned, the rest as in plan N-1`.

**Proof bar.** A test-only switch plans all units in the same round. Compare, for each unit
that would have been reused: its shard and each side file, byte for byte. Then compare whole runs with reuse on and off: patch, `conflicts.json`, `conflicts.txt`,
`steps.proposed`, `stay-explain.N`, `placement-hazards.N`, and the summary without times and
counts of mapped units. Against the **old tool**, compare those run outputs but not the
shards: step 1 changes the `consulted` section. NOT CHECKED: whether a plan shard holds
anything that varies between two equal runs; test that first.

**Tests** (`crates/slip_cli/tests/migrate_run/`; programs to reuse in `refused_openings.rs`,
`refused_openings_shared.rs`, `openings_not_written.rs`, `alias_holds.rs`):
- one refused opening in a header read by 2 of 5 units: 2 planned again, 3 reused;
- the same with a specialization that nothing writes (rule 1), and both rules in one program;
- `an_opening_that_is_refused_again_stays_whole`: three plans, each compared;
- a unit that meets the stayed name **only** through the survey lookup (fails without step 1);
- a unit whose basis entries are equal but whose cut closes differently: planned again;
- a unit that failed in round N: planned again;
- one corpus section that has an extra round, reuse on and off.

**Second unit, independent and small:** make rule 1 a list item that blocks publication, as
`openings` does, with its `stay` line, and look for rule 2 in the same turn. It closes the
undeclared stay and saves that round in every later pass. It changes lists, so it has no
byte-equality bar and must not be mixed with A.

## 5. What an existing run store tells

`R` = the `--rounds-dir`, `S` = the store root, `P` = the one directory in `$S/shards`.

1. **Which rule fired** (`run.log`, live, survives a kill): `grep -E '\] (start|done|failed)' $R/run.log`.
   After `[plan N, read] done`: next step `[fold ...]` = rule 1; `[reduce N]` first = rule 2.
2. **Same from the store:** `ls $S/runs/$P | sort -t. -k3n`. Names are `map.<round>.<start ns>.run`.
   Rounds 1, 2, 3 are plans; 4611686018427387904+4N to +3 are placements;
   9223372036854775808 is the plain map. The plain map starts after the first plan
   that reached `reduce`. So plans before it, except the last, were re-planned by rule 1.
3. **Which names were made to stay after plan 1** (tab-separated: rule, arm, name, key, ...):
   `diff <(awk -F'\t' '$1=="S6"{print $3"\t"$4}' $S/stay-explain.1|sort) <(awk -F'\t' '$1=="S6"{print $3"\t"$4}' $S/stay-explain.2|sort)`.
   Same with 2 and 3. For what follows them, drop the `$1=="S6"` filter.
4. **Reasons and openings, only after the run ended** (`--summary` file):
   `jq '.rounds[-1].site_ladders.unwritten_openings[]|{map_round,units:[.units[]|{name,reason,step,opening}]}' summary.json`
   (rule 2) and `jq '.unwritten_names' summary.json` (rule 1). Also `conflicts.json`, kind
   `opening_not_written`. For a killed run, use refusals in the shards:
   `slip dump $S/shards/$P/map.1/<unit>.shard | jq '.sections.edits.claims[]|select(.stance=="refuse")'` (READ).
5. **How many plans really changed** (the ceiling of A):
   `for f in $S/shards/$P/map.1/*.shard; do b=$(basename $f); cmp -s <(slip dump $f|jq -S '.sections.edits') <(slip dump $S/shards/$P/map.2/$b|jq -S '.sections.edits') || echo $b; done | wc -l`. Edits only: side files are gone.
6. **How many units A would plan again:** needs `changed_basis_entries` on `$S/basis.1` and
   `$S/basis.2` against `.sections.consulted.keys`. No subcommand does it: **not found**. A
   small test or example binary of `slip_reduce` can. It gives a lower bound, because of the
   hole in section 1 and because condition (c) is left out.
7. **Time per step** (only at the end): `jq -r '.steps[]|[.name,.count,.wall_s]|@tsv' $R/run-times.json`.

These commands were written from the code and not run on a store.
