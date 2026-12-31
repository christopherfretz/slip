# Text and test debt of the units landed on 2026-12-30 (items)

Every item is a review finding that was accepted when its unit landed. Nothing here changes what Slip
publishes: texts become true, guards get a test. If an item cannot be done without changing a result,
leave it out and say so in the pull request's text. Line numbers are those of the commit
`8c7e7c25cff38d670e1305ee0da43c609f01e774`; find the place by the name if the number moved.

Two units share this file. **Part A** is WP-1041, **Part B** is WP-1042. Do only your part.

---

# Part A (WP-1041): the placement check and the judge's offers

## A1. WP-1011: the answers kept for direct cuts (`crates/slip_kiln/src/parse.rs`)

- A1.1 (TESTS; near lines 936, 965, 970): three rules of the kept answers have no test. The tests exist
  on the public branch `probes/review-850r2` (`024d3b91e7c6`), file `crates/slip_kiln/src/zz_review_850.rs`:
  `zz_two_policies_that_differ_in_options_only`, `zz_the_same_offset_of_two_files_is_two_cuts`,
  `zz_discovery_asks_kiln_again`. Land them without the `zz_` prefix, in the test module where the
  other tests of these answers are (no new file named `zz_*`, and drop the `mod` line of `lib.rs`). For
  each, name in the WP file the one-line change of `parse.rs` under which it fails, and show that it does.
- A1.2 (TEST or sentence; near line 1098): removing `evidence.hazard_keys.insert(key)` in `observed_at`
  passes every test and changes no output. Add a test only if it takes under 20 lines; else one sentence
  in `docs/wp/WP-1011.md` that says so.
- A1.3 (TEXT; `spec/landed/migrate/WP-1001.md` section 4, after its last sentence, and the same sentence
  in `docs/wp/WP-1011.md`): add

  > The exception is a cut in a withheld file, or in a buffer with no path while any file is withheld:
  > its first question is asked with `PlacementOptions::off()` and no assumption policy, and it gets no
  > question on the observed-unit claim; asked again, it is answered from the unit like any other.

  Read the code first and correct the sentence if it is not what the code does; say so.

## A2. WP-1025: the waived findings (`crates/slip_cli/src/migrate_run/placement.rs`)

- A2.1 (TEST; near line 652): three refusals of the shard reader have no test: instances out of order,
  records out of order or twice, bytes after the last record. Deleting any of the three guards keeps
  the tests green. Add, in `mod tests`:

  ```rust
  #[test]
  fn wp1025_shard_order_and_tail_are_refused() {
      let good = encode_hazards(&Hazards::from([
          ("a".to_owned(), waived(&[1], &["x", "y"])),
          ("b".to_owned(), waived(&[1], &["x"])),
      ]));
      let read = |b: &[u8]| decode_hazards(b, |_| Ok(()), |_, _, _| Ok(()));
      assert!(read(&good).is_ok());
      let swap = |from: &[u8], to: &[u8]| {
          let at = good.windows(from.len()).position(|w| w == from).unwrap();
          let mut bad = good.clone();
          bad[at..at + from.len()].copy_from_slice(to);
          bad
      };
      assert!(read(&swap(b"\x01a", b"\x01c")).is_err(), "record order");
      assert!(read(&swap(b"\x01x\x01y", b"\x01y\x01x")).is_err(), "instance order");
      let mut long = good.clone();
      long.push(0);
      assert!(read(&long).is_err(), "trailing byte");
  }
  ```

  Show that it fails under each of the three deletions.
- A2.2 (TEST; near lines 1198, 1248, 1407): the count line (`waived findings: ...`, printed under the
  harness only) is partly pinned. Three changes keep the tests green: (a) print `cost.distinct` for
  "keys held"; (b) drop `cost.bytes += ...`; (c) drop the reset of `hazard_cost` in `validate_plan`. In
  `wp1025_changing_rounds_total_as_before` pass `first.clone()` as the last round and add:

  ```rust
  let bytes: usize = first.iter().map(|f| encode_hazards(f).len()).sum();
  let line = report.hazard_cost().unwrap();
  let want = format!(" 3 distinct; 5 keys held; {bytes} bytes read in 2 files; ");
  assert!(line.contains(&want), "{line}");
  let mut after = report.clone();
  after.validate_plan(Path::new("unused"), &[], &Prepared::default()).unwrap();
  assert_eq!(after.hazard_cost(), None);
  ```

  Show that each of (a), (b), (c) fails it. Also assert the line in the standard error of ONE test of
  `crates/slip_cli/tests/migrate_run` whose run has such records (for example
  `a8_admits_a_cut_whose_only_refusing_command_has_it_dead` of `wp256_observed_unit.rs`).
- A2.3 (TEXT; `spec/landed/migrate/WP-1025.md` section 4): "the seconds of the stretch" becomes "and the
  seconds spent reading the shards and writing the list, not the whole time in which the top process
  works alone."

## A3. WP-1026: the answers of the placement check (`placement.rs`)

- A3.1 (TEST; near line 1323): the cut number of the count line has no test. `prepare` passes
  `cut_set.len() + more` to `note_answers`; with `more` alone, or `cut_set.len()` alone, every test
  passes, because `crates/slip_cli/tests/migrate_run/wp256_observed_unit.rs` (near 271) asserts
  `" cuts asked, 2 units, "`, which `0 cuts asked` satisfies. Cure: (1) there, assert
  `line.contains("] check: 2 cuts asked, 2 units, ")`; (2) a field `cuts_asked` in `Report`, set in
  `prepare` and passed to `note_answers`, and in the lib test helper `close_all`, before
  `match prepared`: `if prepared.is_ok() { assert_eq!(report.cuts_asked, 4); }`. Show that both one-sided
  forms fail.

## A4. WP-1024: what the judge is offered (`crates/slip_cli/src/migrate_run/judge_sites.rs`)

The shipped code is right; the tests are missing.

- A4.1 (TEST; near lines 171, 176): no test places a body by reader id when readers arrive out of id
  order (`each.insert(at, body)` -> `each.push(body)` passes). Test: with `one_claim(Refuse)`,
  `Offers::add` readers in the id order 1, 3, 2 (and 2, 1) with the texts `to::a`, `to::c`, `to::b`;
  assert that `offers.by_site[&site].get(&id).candidates[0].action` is that reader's text, for each.
- A4.2 (TEST; near line 43): the equality of `Body` is pinned only for the certificate, the text and
  the expected key. Test: two readers at one site whose offers differ only in the claim's stance (Refuse
  / Replace), only in `start` (Full / Rooted), only in a rung, only in `expected.requirement`: each time
  `held().bodies == 2` and each reader's `get()` returns its own values.
- A4.3 (TEST; near lines 479, 491): `Offers::held()`'s `row_bytes` (the list part) and `candidate_bytes`
  are asserted by no test. In `wp1024_sites_with_the_same_readers_hold_one_list` assert both for the
  known shape.
- A4.4 (TEXT; `spec/landed/migrate/WP-1024.md` line 18, and the doc comment of `Readings`): after a
  reader is withheld a site may name an equal body once per reader (`withhold()` never folds
  `Given::Each` back). The sentence: "The list and the single name are made as offers are read and after
  a new key; after a reader is withheld a site may name an equal body once per reader."

---

# Part B (WP-1042): the other units of the day

## B1. WP-1033: the limit tests read the published patch

- B1.1 (TEST; `crates/slip_cli/tests/migrate_run/lost_calls.rs` near 407, the helper
  `one_pass_changes_the_value_with_gcc`, shared by the three `limit_other_compiler_*` tests): it never
  reads `final.patch`. Cure: copy `src/m.cpp` and `src/dep/dep.h` into `root/applied`, run
  `git apply <root>/final.patch` there with the environment `GIT_CEILING_DIRECTORIES=<root>`, assert
  that it succeeds and that `applied/m.cpp` equals `published(&root)`. A change that shows the gap is on
  the public branch `probes/review-871` (`0bce472510f5`, `zz_review871.sh`): the tests must fail under
  it after your change.

## B2. WP-1021 and its merge: no third class of file

- B2.1 (TEST; `crates/slip_cli/tests/round0_key.rs` near 1402): the test
  `own_g_fragment_in_owned_block_moves` keeps only the `--owned` arm of an older test. Add the
  read-only arm on the one pass: with the fragment's folder given as read-only, the fragment's
  declaration stays (one stay by rule S1). Use the options the file's other read-only tests use.
- B2.2 (TEXTS): `spec/verify.md` row O2 still has the clause "a rebuilt file under no root: give its
  directory as a root": remove it or say what holds now (a path is owned or read-only).
  `docs/wp/WP-1021.md` still names `migrate_survey` tests, and `docs/wp/WP-1022.md` says `--rebuilt` is
  still an option: one dated line each that says what main has now (do not rewrite history).
  `bench/ci-shards.toml` has a stale `corpus_survey` line: remove it if no test binary of that name
  exists (`cargo xtask ci --step lint` must stay green; say what checks the file).

## B3. WP-1029: the depth list

- B3.1 (TEXT; `docs/wp/WP-1029.md` line 63): the list of tests near a depth limit omits two limits of
  `slip_digest`: the order walk's `DEPTH_LIMIT` 1024 (`crates/slip_digest/src/order.rs` 29 and 80; test
  `s3_4_a_colliding_key_no_unit_has` in `crates/slip_digest/tests/spelling.rs`) and the nesting limit of
  default arguments `REACH_LIMIT` (`expr_misc.rs` 296; unit test
  `expr_misc::reach_tests::the_nesting_limit_does_not_depend_on_the_order`). Run both at opt-level 1
  and 0, say that they answer the same, and add the two names.

## B4. One test that depends on the length of the test root

- B4.1 (TEST; crate `slip_exec`, `unusable_jobserver_leaves_the_implicit_token`): it fails with "path
  must be shorter than SUN_LEN" when `SLIP_TEST_ROOT` is long (seen with process ids of five digits).
  Cure in the test: make its socket under a short directory of its own (as the other socket tests of
  the crate do, if one does), not under the long root. Show it passing with a `SLIP_TEST_ROOT` of 90
  bytes.

## B5. WP-1027: two names that are equal after the cut (LAST; only if B1 to B4 are done)

- B5.1 (CODE + TEST; `crates/slip_verify/src/outcome.rs` near 390, `clip`, and
  `crates/slip_cli/src/verify_sites.rs` 468 to 481, `tier_with_sites`): two templates whose names share
  their first 4,096 bytes are ONE row of `by_outcome.templates` with both keys. Nothing is refused and
  the totals are right, so no verdict changes. Cure: cut shorter and append a short digest of the whole
  string, ONE form in both writers, stated in `spec/model.md`. Test
  `wp1027_two_templates_that_are_equal_after_the_cut_stay_two_rows`: take
  `crates/slip_cli/tests/wrong-images/wp342/c1-control` (pre and post), replace the template
  `Head_base` by two copies named 4,200 times `H` + `_a` (used for the first base) and 4,200 times `H` +
  `_b` (for the second); `slip parse`, `slip declare`, `slip verify` as the tests of that folder do;
  dump the post verify shard: today `by_outcome.keys` 2 and ONE row with keys 2; wanted: two rows with
  keys 1 each. A name under 4,096 bytes must be stored as it is today, byte for byte (assert it). If
  the change touches more than the two writers and the spec, stop and hand the item back as a design
  note.
- B5.2 (TEXT; `docs/wp/WP-1027.md` rows 57, 58): add `verify_sites.rs` `tier_with_sites` to the writers;
  the last column of row 57: "declared_site: the kind is the site's place, cut there, merges".
