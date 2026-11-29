The harness refused the write to `/Volumes/AgentWork/slip-helper/.build/review-187/b/findings.md` (subagents may not write report files), so the full text is below.

# WP-187 FR1 re-check (head 87da788c, worktree rev-187b)

**Verdict:** FR1 closes MF1, MF2 and MF3. With no site kind on, production is byte-identical. I found no wrong answer. Two test gaps remain:
- a third ambiguity mutant (A3) survives;
- nothing pins the job-level gate (B6 and B7 survive).

Neither changes a verdict today. Each should be closed before G-dep or G-str turns a site kind on.

## Wrong-answer
None.
- **Step 2r:** I tried 14 attack shapes on alternates and the payload binding. No pair the spec refuses was accepted.
- **Collisions:** the corpus probe parsed 1919 files and gave 354 units with sites, 72 distinct signatures and 0 collisions.
- **Production:**
  - The pitfall reports at the head equal those of the `has_namespace_rule → false` mutant, and those of the gate-forced-on mutant. All 1385 files in each run are identical apart from the `plan` and `run` ids.

## Must-fix
None.

## Should-fix

**S1. Marked and unmarked parts are not told apart by any test (A3 survives).**
- **Where:** `crates/slip_digest/src/relax.rs:253-256` (`encode_marked_content`).
- **Mutant:** `e.uv(1).bytes(p)` → `e.uv(0).bytes(p)`. It survives `slip_digest --test relaxed`.
- **Effect:** under the mutant, `[Marked(x)]` and `[Unmarked(x)]` encode to the same bytes. Two strings that differ only in which stretch is marked would then give equal `stream'` once G-str is on.
- **Status:** the code is right; it is the MF3 pattern for the part tag. The M4 test (`tests/relaxed.rs:777`) covers only the length prefixes.
- **Fix:** add `assert_ne!(encode_marked_content(0, &t, &[Marked(b"x")]), encode_marked_content(0, &t, &[Unmarked(b"x")]))`. Ideally also add one walk-level pair through a predicate.

**S2. The SF5 gate holds, but no test would catch losing it (B6 and B7 survive).**
- **Where:** `crates/slip_cli/src/verify_job.rs`:
  - `relaxed_active` at :299;
  - `post_walk` at :355;
  - `overlay_walk` at :521 and :529;
  - `pre_image` at :755.
- **Mutants:** both survive the whole `slip_cli --test verify_job` suite.
  - B6: `relaxed_active` returns `has_namespace_rule` only, which is FR0's behaviour.
  - B7: `post_walk` always takes the relaxed path.
- **Why:** `wp187_step4_parse_options_and_production_invariance` (`tests/verify_job.rs:4971`) checks the helper `step4_parse_options`, the absence of section 42 and the counters. The parse options the job actually uses are not checked. Under B6 the pitfall reports are still identical (that is the "relaxon" run), so the gate is visible only as cost.
- **Fix:**
  - Route all three sites through one helper, e.g. `job_parse_options(declared, base)`, the way step 4 uses `step4_parse_options`.
  - Test it: with a namespace-rule `Declared` and `any_site_enabled() == false`, `written` and `pp_record` must be off.
  - Or unit-test `relaxed_active(&ns_decl) == false` and make `post_walk` call the helper.

## Notes

**N-a. The payload binding pins the bytes, not the split** (`crates/slip_model/src/relaxed.rs:157-171`, used at `compare.rs:932-938`).
- `set_payload_digest_checked([a, bc]) == set_payload_digest_checked([ab, c])`.
- Probe `zz_b_sf1_split_collision`: the true post split `{a, bd}`, with `bd` in `created`, is refused. The same bytes split as `{ab, d}` are accepted.
- This adds little to what a lying predicate can already do, since it supplies `key` and `scoped` too. Real refs come from `write_ref` and appear self-delimiting, and SF1's aim (catching empty or partial `elems`) is met.
- **Fix, if wanted:** have the walk record each element's `ref_bytes` from `write_refs_sorted`'s `encoded` vector, rather than taking them from the predicate.

**N-b. "Neither image" is enforced with post alternates only** (`compare.rs:1053-1062`; caller `verify_job.rs:778`).
- This is correct today. The pre walk has no rules, so `ns_refs::alternates` returns early (`ns_refs.rs:1179`) and the pre image never has alternates.
- `compare_groups_relaxed` passes `&[]`. It has no production caller.
- If a pre image ever carries alternates, `pre.alt` has to be added to `alt_keys`. The landed note says "either image".

**N-c. SF6 item 8 lists too few `spelling_off` entry points** (`spec/digest.md:1497-1515`).
- The text names only `expr_dep::profile_expr`. The flag is also raised in the same stream by:
  - `write_written_nns` (`types.rs:722`);
  - `write_args` (`types.rs:803`);
  - defaults in `templ::decl_maps` (`templ.rs:609`);
  - `own_spelling.rs:864` and `:887`.
- Each of these is still a fixed grammar position (canonical NNS, canonical args, a default's canonical arg), so the argument holds.
- `detached`, which `in_own_stream` (`walk.rs:724`) also reads, is not mentioned.
- **Fix:** list them in item 8.

**N-d. SF3: the four causes cannot be reached separately from Kiln.**
- `from_written_refs` sets `pattern_nodes = spec_rows = written_ok`. This is documented, because Kiln has no separate switches.
- The four combinations are reachable only through a struct literal, which is what the tests do.
- FR1-11 (M12) is killed by the lib unit test and not by `--test relaxed`.

**N-e. A flaky test on main, not from WP-187.**
- `wp167_compile_isolates_tmp_and_disables_crash_diagnostics` (`crates/slip_cli/tests/pitfalls.rs:2120-2140`) failed once with ETXTBSY (os error 26). It writes `fake-clang`, then runs it while other test threads fork. This is a race between writing the file and running it.
- The rerun passed. Fix: write it to a temporary name, close it, then rename.

**N-f. Concurrent sweeps can eat kept pitfall reports.**
- Other processes sweep kept pitfall work directories under the shared `SLIP_TEST_ROOT`. My first `SLIP_PITFALLS_KEEP=1` copy got 111 of 1385 files.
- I reran with a private `SLIP_TEST_ROOT=/build/slip-helper/test-rev187b` (now removed).
- Future comparisons need a private root.

## First-review items

| Item | Status | Evidence |
|---|---|---|
| MF1 | **closed** | See "MF1 attacks" below. |
| MF2 | **closed** | `zz_b_mf2_keyless_bound` refuses, and the same pair with a key is accepted. FR1-2 is killed. |
| MF3 | **closed** | M2, M3 (on Found and on Oper), M4 and M5 are each killed by an assertion on the digests or bytes, not by a panic. M2 and M3 are checked against a spec-built `relaxed` digest, M4 and M5 by `assert_ne` on two encoder inputs. Own mutant A1 (drop the tag before a fact site) is killed; A3 survives (S1). |
| SF1 | **closed**, residual N-a | See "SF1 attacks" below. |
| SF2 | **closed**, test gap S1 | The encoding is self-delimiting for every content: `uv` tag, a fixed 32-byte digest, `count`, and per part a `uv` tag then `uv` length then bytes. A split of the same text into different parts only refuses. |
| SF3 | **closed**, N-d | `from_written_refs` and the `from_unit` test cover the four parse combinations. FR1-11 is killed. |
| SF4 | **closed** | Per-cause counters are emitted only from `RelaxState`, which exists only under `digest_relaxed`. The gate is off in production, so no counters appear. The pitfalls agree. |
| SF5 | **closed**, unguarded (S2) | See "Production with no site kind on" below. |
| SF6 | **closed**, N-c | — |
| SF7 | **closed** per FR1's table | I did not re-run M6, M7, M8 or M14. |
| N1 | closed | FR1-13 is killed: without the `assert!`, the slice panics and its message does not match. |
| N2 | closed | Gated off. |
| N3 | unchanged | Fails closed. |
| N4 | closed | `name` is populated and clipped. |
| N5 | closed | — |
| N6 | closed | — |
| N7 | closed | `spec/landed/verify/WP-187.md:57-75`. |
| N8 | holds | — |

**MF1 attacks.**
- **Isolation:** I re-ran the probe with bound payloads, because the first review's probe would now be refused by SF1. That is `zz_b_mf1_alternates_isolated`: the baseline is accepted, and all of the following refuse:
  - `written_key == k`;
  - only `alt_key == k`;
  - an alternate in another compared group;
  - an alternate in a group that is not compared;
  - k last among 41 alternates.
- **No over-refusal:** an unrelated alternate is still accepted.
- **V:** `zz_b_mf1_derived_key_named_by_alternate` refuses.
- **Call sites:** both call sites (`compare.rs:1153` for D, `:1235` for V) pass `alt_keys`.
  - B2 passes `&[]` at V. It is killed only by my V probe; `tests/relaxed.rs` covers D only. Adding the V case there would help.
  - B1 (drop the `alt_key` push) is killed.
- **Encoding:** a `Digest` is `[u8; 32]` with a derived `Ord`, so one key has one encoding and sorting and lookup cannot miss.
- **One side only:** see N-b.

**SF1 attacks.**
- **Order:** elements in another order are accepted, which is correct: the binding sorts.
- **Duplicates:**
  - A duplicate on one side, with the same or a different key, is refused.
  - B3 (drop the duplicate check) survives the verify tests: a duplicate also changes the count, so it is refused anyway. The model test kills B3.
- **Empty `elems`:** refused when the payload is not empty.
- **Swapped payloads:**
  - With the other side's payload, the payloads are equal, so comparison fails closed with `RelaxedNoSiteDiff`.
  - A bogus payload is refused.
- **Real walk payloads:** `payload_digest` hashes exactly the strict bytes at the site: `count ‖ sorted, deduplicated write_ref bytes` from `refs.rs:142-156`.
  - The corpus probe derives elements from real walk payloads (count 0 or 1) and checks `set_payload_digest_checked(elems) == Some(payload)`: 54 sites, 30 of them non-empty, all equal.
  - B5 drops `count` in both helpers. It survives `slip_verify` and `slip_digest --test relaxed`, and is killed by `slip_model`'s `set_payload_digest_binds_sorted_refs_and_rejects_duplicates` and by my corpus probe.

**Production with no site kind on.**
- `Relax::any_site_enabled()` is `const false`. With it, `relaxed_active` is false at all three sites, so:
  - `post_walk` takes main's `parse_looking` and `digest_kept` path;
  - `overlay_walk` uses `options |= false`, makes no tables and calls `digest_kept`;
  - `pre_image` takes main's `parse` and `digest` path.
- No written, no pp_record, no `RelaxTables`, no `digest_relaxed`. `Output.relaxed` is empty.
- `collect_relaxed` returns early without `w.relax`, and the walk hooks need `w.relax` or `w.unit.relax`.
- Section 42 is `None`, and `verify.relaxed.*` are all 0, so none is emitted.
- The diff against main in `verify_job.rs` is only gated code.

## Regressions
- `slip_digest --test relaxed`: 12/12 pass. The relax lib unit tests pass inside the mutant runs.
- `slip_verify --test relaxed`: 14/14. `slip_verify --lib`: 0 tests.
- `slip_cli --test pitfalls`: "100 rows, 403 trees: PASS 389 XFAIL 14 FAIL 0 XPASS 0 ERROR 0". That is the first review's 385/14 on 98 rows plus main's n49 and n50 (2 rows, 4 trees, PASS). It is the same in all three builds (head, nsfalse, relaxon).
- No status 137 and no `capped-run … killed`.

## Mutation table
Each mutant was applied alone and reverted with `git checkout`. Tests named `zz_*` are my probes.

| # | Mutant | Result | Killed by |
|---|---|---|---|
| M2 | `list'` non-site 0 byte | killed | `m2_list_prime_zero_byte_before_non_site_fact` (digest ≠ spec) |
| M3a | undue `count(0)`, Found | killed | `m3_undue_list_…` (digest) |
| M3b | undue `count(0)`, Oper | killed | `m3_undue_list_…` (Oper assertion, digest) |
| M4 | unmarked length prefix | killed | `m4_marked_content_…` (`assert_ne` bytes) |
| M5 | `sel` per-site count | killed | `m5_sel_encodes_…` (`assert_ne` bytes) |
| FR1-1 | drop `alt_keys` check | killed | `zz_step_2r_with_alternate_for_key`, zz_b ×2 |
| FR1-2 | keyless → `is_some_and` | killed | `step_2r_refuses_keyless_differing_element`, zz_b |
| FR1-3 | drop binding | killed | `step_2r_refuses_set_site_payload_mismatch`, zz_b |
| FR1-11 | M12, `unrecorded` ignored | killed | `relax::tests::from_written_refs_fails_closed_…` (lib only) |
| FR1-13 | drop `finish` assert | killed | `relax::tests::finish_panics_on_*` (×3) |
| A1 | drop tag before a fact site (`own_spelling.rs:369`) | killed | `fact_list_empty_to_nonempty_…`, m2, m3 |
| A3 | Marked tag 1 → 0 (`relax.rs:256`) | **survived** | — (S1) |
| B1 | `alternate_keys` drops `alt_key` | killed | `zz_step_2r_with_alternate_for_key`, zz_b |
| B2 | V call passes `&[]` | killed (probe only) | `zz_b_mf1_derived_key_named_by_alternate` |
| B3 | drop duplicate check | killed | `slip_model` `set_payload_digest_binds_…` (verify tests survive) |
| B4 | drop post-side binding | killed | `step_2r_refuses_set_site_payload_mismatch`, zz_b |
| B5 | drop `count` in both payload helpers | killed | `slip_model` `set_payload_digest_binds_…`, `zz_corpus_…` |
| B6 | `relaxed_active` ignores `any_site_enabled` | **survived** | — (S2; pitfalls identical too) |
| B7 | `post_walk` always relaxed | **survived** | — (S2) |

## Files
All under `/Volumes/AgentWork/slip-helper/.build/review-187/b/`. The worktree's `git status --short` is empty.
- Probes (the originals are deleted): `probes/slip_verify-zz_review187b.rs`, `probes/slip_digest-zz_review187b.rs`.
- Logs: `verify-tests.log`, `verify-probe.log`, `digest-tests.log`.
- Pitfalls: `pit-{head,nsfalse,relaxon}.log` and `-reports/`, `pit.sh`. The first, swept attempt is in `old/`.
- Mutants: `mutants.py`, `mut/*.log`, `mut/results.log`.