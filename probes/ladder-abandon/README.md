# Ladder slice stops `pass_abandoned`: corpus trigger (Slip 7c5566ae3602)

Slip 7c5566ae3602 (Kiln submodule 147b63a1d8fd), LLVM 19.1.7 lib-support slice
(157 C++ commands), `slip migrate run ... --site-ladders --judge-rounds 10
--max-rounds 8 -j 6`, release build.

## Reproduced, in both configurations

| setup | result |
|---|---|
| x86_64 cross-parse database (157 commands + `--target=x86_64-unknown-linux-gnu`) plus the four BLAKE3 `.S` entries, `--closed-world --placement-assumptions` (assumptions then disabled by the excluded entries: the reviewer's condition) | `1 round(s) (pass_abandoned)`, 0 changed files, judge_rounds 1, pins 200 (all rung 0, reason `diagnostic`), refutations 2068 unedited + 302 unattributed; first recheck failure `SpecializationWithoutTemplate(DeclId(72481))` in `lib/Support/YAMLTraits.cpp` (the reviewer's id) |
| aarch64 database, no closed-world flags (assumptions off) | same stop, same pins, same four failing readers and the same declarations (ids differ: 72457 ...) |

Wall about 9 minutes each. The placement-assumption gate is
`crates/slip_cli/src/migrate_run.rs` (`complete_placement_population`, about
line 428).

## Trigger chain

1. Judge pass 1 refutes unedited sites by post-image diagnostics; the sweep pins
   `ladder.subjects ∩ movers` of each refuted site
   (`crates/slip_cli/src/migrate_run/sweep.rs`, `self.pins.insert`, about line
   302; also about line 703). The pin set is NOT closed over the
   primary/specialization ties.
2. Two of the 200 pins are primary class templates:
   - `llvm::yaml::ScalarTraits` (primary at `llvm/include/llvm/Support/YAMLTraits.h:148`),
     pinned by the refutation at `llvm/lib/Support/YAMLTraits.cpp:909`
     (`void ScalarTraits<bool>::output(...)`, an out-of-line member definition
     at global scope under `using namespace llvm; using namespace yaml;`,
     left unedited), diagnostic `variable has incomplete type 'void'`
     (the unedited name no longer finds the moved template).
   - `llvm::yaml::SequenceElementTraits` (primary at `YAMLTraits.h:259`),
     pinned by the refutation at `YAMLTraits.h:2065`, inside the replacement
     list of macro `LLVM_YAML_IS_SEQUENCE_VECTOR_IMPL` (it opens
     `namespace llvm { namespace yaml {` itself and writes
     `template <> struct SequenceElementTraits<TYPE>`; the macro body is not
     edited), diagnostics `no template named 'SequenceElementTraits'; did you
     mean 'mason::yaml::SequenceElementTraits'?` and `class template
     specialization of 'SequenceElementTraits' not in a namespace enclosing
     'yaml'`.
   Both refutations: rung 0, blame `unedited`, reason `diagnostic`. Neither is
   a stringized macro argument.
3. Their specializations written in ordinary header text are separate keyed
   units and still move:
   - `ScalarTraits<packed_endian_specific_integral<...>>` partial
     specialization, `YAMLTraits.h:1299` (DeclId 72481 in the YAMLTraits.cpp
     unit: the reported failure).
   - `SequenceElementTraits<T, enable_if_t<is_fundamental_v<T>>>` partial,
     `YAMLTraits.h:2026`; explicit `<std::string>` 2031, `<StringRef>` 2034,
     `<std::pair<std::string, std::string>>` 2037.
4. The pin set changes the stays, so `Offers::recheck_definitions`
   (`crates/slip_cli/src/migrate_run/judge_sites.rs`, about line 580) re-reads the
   affected readers (134 on the reviewer host; not counted here); `slip_refactor::relocate::requalify::recheck::recheck_definitions`
   (`crates/slip_refactor/src/relocate/requalify/recheck.rs`) puts a moving
   specialization in `moved` and calls Kiln's `DeclIdentityMove::new`
   (`kiln/crates/kiln_sema/src/bmi_ast/inst/identity/movement.rs`, about line 158),
   which refuses `SpecializationWithoutTemplate` because the owner stays.
5. `recheck_definitions` returns false -> sweep `stop = "pass_abandoned"`
   (`sweep.rs`, about line 511).

Readers whose recheck fails (all checked, not only the first):
`lib/Support/YAMLTraits.cpp`, `lib/Support/Timer.cpp`,
`lib/Support/AMDGPUMetadata.cpp`, `lib/Support/Statistic.cpp`. Each lists the
same five pairs (two primaries above). No other recheck error appears among
the affected readers: there is no second, different trigger in pass 1. Raw lines:
`instrumentation-output.txt` (from `instrumentation.diff`: Kiln's
`DeclIdentityMove::specializations_without_template` printed per reader, and
the recheck loop continued past failures).

Same class as the small reduction (primary pinned at rung 0, a separately
keyed specialization still moves), but the corpus refutations are plain
diagnostics at unedited sites (an out-of-line member definition reached through
using-directives, and a macro replacement list), not stringized macro
arguments. A fixture for the fix should cover a pin whose refutation is an
ordinary diagnostic, not only the stringized case.

## Where the planner keeps a template with its specializations

- Same-side links: `crates/slip_refactor/src/relocate/primaries.rs` (`collect`,
  explicit/partial specializations and deduction guides -> `PrimariesFact`);
  the fold reads them (`crates/slip_reduce/src/fold.rs`, `FACT_KIND_PRIMARIES`,
  about line 1704) and propagates stays in both directions (S7, about lines
  2226-2245; `check_ties` about line 2307).
- Keyless specializations: `crates/slip_refactor/src/relocate/keyless.rs`
  `specialisation_ties` (about line 50).
- The sweep already has the closure: `slip_reduce::fold::Physical`
  (`crates/slip_reduce/src/fold/physical.rs`, `tie` line 50, `close` line 55),
  built from the same primary->dependents links (`fold.rs` about line 2177).
  Withdrawal uses it (`crates/slip_cli/src/migrate_run/sweep/withdraw.rs`
  about line 225, `table.close(roots)`); pin adoption in `sweep.rs` does not.

## Not determined

- Why the base f42411b74 (143 pins, 10 judge rounds) does not hit it: not run
  here. The head changes judge diagnostic attribution
  (`crates/slip_kiln/src/parse/diagnostics.rs` is new); inferred, not
  observed, that the base did not attribute these two refutations to the
  primaries' keys.
- Whether later judge passes would hit other recheck errors once this is fixed.
