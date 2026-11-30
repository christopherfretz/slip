I recommend **FIX**. Nothing in section 48 can change a verdict, refusal or exit code, and the coordinator's merge resolution is correct. But the note's `--rebuilt` advice drops the safety condition the spec requires, and on the real BitTest case following that advice does not reach verified.

Probe commits (not pushed) are in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-nsgap`: `8372797ae` and `7d17938ab`. The probes are in `crates/slip_cli/tests/zz_reviewnsgap.rs`, and the LLVM harness is in `zz_reviewnsgap_llvm.rs` plus the `zz_reviewnsgap_llvm/BitTest` directory. No source file is modified, and `/build/slip-helper/zz-reviewnsgap` has been removed.

## Findings

**MF1 — the note's `--rebuilt` advice leaves out the required safety condition.**
- The existing `hint:` in `spec/verify.md` §9.4 says "(only if no binary outside this run was compiled against it)". `spec/edits.md` §2.1 defines rebuilt as "compiled from source in every binary that holds its names".
- The new note says only "pass --rebuilt <file> (or its directory) if built from source with this run, or add it to --owned". That is weaker, and "(or its directory)" widens it to a whole directory. The same condition applies to `--owned`.
- The note fires for any mismatch or stale observer that has a cut, even when the cut is not the cause. Probe `zz_q2_unrelated_mismatch_gets_the_note`: a real semantic edit in `main.cpp`, plus an unrelated read-only `opt/dep.h` that includes owned `unrel.h`, still prints "pass --rebuilt opt/dep.h". On LLVM, every gtest-based unit test carries these cuts, so every real mismatch there will suggest marking gtest rebuilt.
- Fix: use the `hint:` condition wording for both options, and say the cut "may explain" the mismatch. Then update the `spec/verify.md` row and the exact-text test in `slip_verify/tests/rebuilt.rs`.

**SF1 — Q4: following the advice on BitTest still gives `mismatch`, not `verified`.**
- Debug build, 60.6 s for both cases.
- Without `--rebuilt`: `mismatch`, with Changed 19 and Removed 45. Two notes, which match neon's trace:
  - `gtest/gtest-printers.h`: entered `gtest/internal/custom/gtest-printers.h`; WP-180 tainted `ADL.h`, `DenseMapInfo.h`, `STLForwardCompat.h`, `bit.h` and 6 others.
  - `gtest/internal/gtest-port.h`: entered the custom `gtest-port.h`; tainted `raw_ostream.h`.
- With `--rebuilt <corpus>/src/third-party/unittest`: no cuts, 194 strings accepted, Changed and Removed both 0. But the verdict is still **`mismatch`, with 64 `Indeterminate` findings**. They are all in gtest headers (`gtest-matchers.h` 25, `gtest-param-util.h` 22, `gtest-internal.h` 8, `gtest-port.h` 6, `gtest.h` 2, `gtest-assertion-result.h` 1). Each one has `unsupported kiln/pattern-mem-initializers`, the known Kiln gap tracked as Kiln WP-3026.
- So neon's diagnosis of the Changed/Removed findings is sound, with no digest or Kiln defect behind them. But the handback leaves out that the observer does not verify: once gtest is rebuilt or owned, BitTest stays blocked on that Kiln gap. That matters for the migration path on LLVM unit tests.

**SF2 — test gaps; three mutants are not caught by any permanent (non-zz) test.**
- **Q1:** a fold that sets `all_good = false` survives every non-zz test, so nothing asserts the run verdict stays verified when a cut is present. The killer is my `zz_q1_cut_on_verified_observer_keeps_run_verified`. Fix: add `assert_eq!(ran.verdict, RunVerdict::Verified)` to V5 and to the folding test's verified case.
- **Producer-side caps:** removing the per-cutter file cap (N6) or the 16-cutter cap (Q3b) is caught only by `zz_q3_caps_and_order`. These caps do matter for verdicts: a regression there produces an invalid shard, and the observer is refused.
- **Q3:** an `entered_more` fold where the last observer wins (so the result depends on plan order) survives everything.

**WA1 — a chain of read-only files is fixed one link per run.** The note names only the nearest read-only file. In probe `zz_q2_two_read_only_cutters_in_a_chain` (`opt/outer.h → opt2/inner.h → s/lib.h`), passing `--rebuilt opt2/inner.h` still gives `mismatch`. The next note names `outer.h`, with "entered: inner.h", a rebuilt file described as "owned header(s)". Marking both rebuilt gives `verified`.

**WA2 — the 16-cutter cap drops cutters silently.** There is no `cuts_more` field, so neither the report nor the "N more" line can count what was dropped (probe `zz_q3_caps_and_order`: `c16.h` is gone). In the report JSON, `entered_more` is a bool while in the shard it is a count. The text shows "+12+ more" when 16 or more are hidden.

**WA3 — spec gaps.** The report-JSON member `agreement.read_only_cuts` is missing from the JSON layout in `spec/verify.md` §9.4. The code comments cite §2.1 and §9.1, which contain no section-48 text; `spec/model.md` cites §9.3 and §9.4.

**WA4 — V4 advises `--rebuilt` for a file the user passed as `--readonly`.** Followed literally, that is refused ("a rebuilt entry is also in readonly").

**WA5 — include cycle reported as taint.** In probe `zz_q3_cycle`, `a.h` is entered directly through `opt/dep.h`, but the self-skip inside `b.h` makes both `a.h` and `b.h` appear as "WP-180 tainted". The cutter named is correct.

## Answers

**1. Never alters verdicts: yes, it never does.**
- The walk only inserts into new fields. `boundary_file_below` only reads, and `include_chain_info` was already called on that path; the `At` results are unchanged.
- `cut_details` reaches only `read_only_cuts_section`.
- The section is produced only under non-empty rules (counting needs them), on an `ok` verify shard (every `finish` path comes after the `Ok` check).
- The `!has_rules()` refusal can only hit a foreign or forged shard.
- The fold runs after every refusal check in `read_sections`, and nothing after it can return `Err`.
- A malformed section 48 is refused like any malformed section; an absent one reads as before. The only way a valid shard could break is a producer-cap regression (SF2).
- The critical id is intentional: the test asserts the id is below `FIRST_IGNORABLE`, and it matches sections 44 and 47. Old readers refuse new shards, so a mixed-version run (old coordinator, new worker) is refused as with 47. A new reader resuming old shards just has no notes. Ids from 64 up are ignorable and suit informational data, and the critical ids 49–63 are running out.

**2. Is the note correct?** It names the right cutter for `#include MACRO`, `#include_next`, a forwarding hook (V7), `-include` used both ways, `#pragma once` reached two ways, and taint from a different chain. All probes pass. The condition wording is MF1; the read-only chain is WA1.

**3. The climb and the caps.** The climb follows the same `buffer_of`/`include_loc` chain as `include_chain_info`, and the memo's cutter always comes from the same chain above. Cycles, `-include` and `<…>` buffers behave correctly. The caps are deterministic: the report JSON is identical for plans `[m1, m2]` and `[m2, m1]`. One small under-report: the memo is keyed by (cutter, file), so a second boundary under the same cutter is not recorded.

**4. The diagnosis.** It holds for the Changed and Removed findings, but the observer does not reach verified (SF1).

**5. Mutants.** Neon's six were not listed in the PR or in `.build`, so N1–N6 are six I reconstructed on the same lines. Q2 as first written was equivalent to the original and was rerun as Q2b. Results are in `/Volumes/AgentWork/slip-helper/.build/review-nsgap/mut/results.txt`.

| Mutant | Non-zz test that kills it |
|---|---|
| N1 taint not recorded | `slip_cli` `rebuilt::vendored_hook_and_wp180_taint_hint_and_verified`, `read_only_cuts_variant_sweep` |
| N2 boundary = the file itself | `slip_cli` `rebuilt::read_only_cuts_variant_sweep_no_false_hint_and_forwarding` |
| N3 mismatch observers not marked | `slip_verify` `rebuilt::read_only_cuts_text_and_json_folding` (and the 3 CLI tests) |
| N4 no ascending check | `slip_model` `read_only_cuts::section_48_invariants` |
| N5 no "no rules" refusal | `slip_verify` `rebuilt::read_only_cuts_text_and_json_folding` |
| N6 no per-cutter file cap | **none** (zz `zz_q3_caps_and_order` only) |
| Q1 fold changes the run verdict | **none** (zz `zz_q1_cut_on_verified_observer_keeps_run_verified` only) |
| Q2b climb goes past the cutter | `slip_cli` `rebuilt::read_only_cuts_variant_sweep_no_false_hint_and_forwarding`, `vendored_hook…` |
| Q3 `entered_more` last wins | **survives everything** |
| Q3b no 16-cutter cap | **none** (zz `zz_q3_caps_and_order` only) |

Probe commit hash: `7d17938ab` (on top of `8372797ae`).