# SupportTests stayer triage, Slip #266 R2

**Proposed Slip package — retry file-text lookup after multiple refused openings get pinned.** Start with the 12 YAML trait and helper roots below. They account for 90 stayers, including 78 S7 dependents. This is a testable upper bound on that cohort. No change in accepted movement has yet been measured.

The run on Slip `1a7d394df` and Kiln `bc441d23d` moved 1,668 of 3,889 owned units (42.9%) with zero wrong and zero Clang rejects. All 2,221 owned stayers are in [stayers.tsv](stayers.tsv). The survey reproduces both sides by digest using the fold's ever-owned and ever-unit flags. Exclude 74 unit-text joins, 59 unnamed primary dependents, 21 positional unnamed entries and three unnamed pins from the raw 2,378. The 22 lost-reach diagnostics are separate.

## Candidate ranking

| Priority | Evidence in R2 | Direct roots | Cohort including dependents | Next proof |
|---|---|---:|---:|---|
| 1 | YAMLTraits.h, common five-reader refusals | 12 | 90 | Slip can refold after fresh opening pins, then re-ask Kiln about actual split lookup. |
| 2 | Casting.h only | 11 | 27 | Replay split-session availability and position-builtin refusals at these ranges. Keep refusals without a common certified spelling. |
| 3 | unittests/Support/Path.cpp only | 20 | 23 | Separate stringized macro arguments from other refusals and check the argument, post-image and Verify receipts. |
| 4 | FormatProviders.h only | 12 | 12 | Check concrete sessions and the nominal image refusal for formatter helpers. |

Rank by the number of units whose recorded paths end at one pure lookup pin, with candidate refusal ranges in one physical file, excluding all R1 losses and paths through ordinary-lookup edges or ADL. [lookup.tsv](lookup.tsv) lists more files. The Path cohort would be 60 if the 37 paths through forwarding candidates were included. The refusal file may differ from the declaring file. [owners.tsv](owners.tsv) keeps every owned declaration file together for each unit, including the 39 units with multiple files.

### First package

In round 1 the same five readers refuse 42 file-text ranges across the 12 roots. The ledger charges 28 active sites. They read YAMLTraits.h from YAMLIOTest.cpp, AMDGPUMetadata.cpp, Statistic.cpp, Timer.cpp and YAMLTraits.cpp. All five also report macro-body refusals at YAMLTraits.h offsets 73333, 73386, 73439 and 73492. Each of those openings has a pin. Earlier targeted control replay saw these four refused openings in YAMLIOTest.cpp. The current EditSet proves co-occurrence. A fresh instrumented replay must establish causality at each reader before implementation.

MappingTraits accounts for 35, ScalarTraits 24, ScalarEnumerationTraits 11 and SequenceTraits 6. [yaml.tsv](yaml.tsv) includes a thirteenth single-reader key, raw_svector_ostream, excluded from the 90. None of the 90 depends on an S4 or kind-35 edge in its recorded chain. They are separate from the 55 R1 losses.

1. In the probe, record every refused opening that prevented a concrete split session, with the exact physical range and reader. Include macro-generated openings only when the refusal maps to an actual pin. Compare the result after one refold with the independent opening pins retained. Stop if the session remains unavailable or there is no measurable gain.
2. If the replay supports it, extend `World::split_blocker`, claim receipts and `lookup_retries`. Require complete per-reader evidence and fresh independent pins covering each blocker. Retry each affected file-text lookup at most once. Keep the ordinary refusal for incomplete coverage, conflicting sites, a repeated blocker, or no new pin. Do not waive a macro refusal or publish a deferred image.
3. Test two macro openings, mixed ordinary and macro openings, a reader lacking evidence, a repeated refusal and the round cap. Re-run both targets with the same Kiln and guard-refold control, preserving Verify and Clang checks. Report net movement and wrong 0.

## Exclusive accounting

| Recorded family | Units | Interpretation and owner |
|---|---:|---|
| llvm::Value alone | 1,312 | S2 used declared-only members. Keep the boundary. Slip -170 and -214/-209 own the selection and forwarding alternatives. |
| Image lookup | 461 | 229 pure roots before F2. Slip split-session and retry logic, with Kiln image and lookup receipts. |
| Declarator or directive | 142 | 129 roots, including mixed classes. Check Slip -197/-206 and retained declarator and directive receipts first. |
| Opening | 60 | Includes mixed tags. Slip block planning and Kiln placement. No per-hazard attribution on the pre-census R2 pin. |
| Lost from R1 | 55 | 42 direct pins, seven S7, six S4. The queued F2 retry targets 33 collateral round-6 pins. |
| Unnamed anchor | 46 | Slip anchor selection needs a nameable Kiln reference. |
| Macro body | 38 | Slip replacement-list constraints and all expansion readers. Includes mixed classes. |
| Multiple families | 37 | Recorded roots in different families. No single fix credited. |
| Rebuilt | 32 | 29 pins and three S1g seeds. Generated TargetParser text requires generator support. |
| Truncated S4 path | 25 | 12 S4 witnesses have over three parents. Obtain full kind-7 rows for these and their descendants. |
| Other | 12 | Four found-split, four unnamed-view, two contested, one in-place namespace and one macro-session case. Check Slip view and claim reconciliation. |
| llvm::User | 1 | S2 used declared-only members. Keep the boundary. |

The first witness is a path through the fold, not proof of a unique cause. [buckets.tsv](buckets.tsv) counts route overlap. Assign actual R1 losses first, then truncated S4 paths, then root families. Of the 1,374 paths that reach Value, 1,312 are exclusive after these exclusions. Both S2 roots stop at their declared-only boundary. Their member lists also truncate to three. The freeze had 553 pins and [550 owned pins](pins.tsv). Candidate ranges include deferred sites. The active pin counts and final refusal classes reconcile with the ledger. The census residual uniquely resolves the three ambiguous spell codes on file_t, PadAdapter and RepeatAdapter.

All 631 ordinary lookup witnesses join kind 35. The exporter reads all 297 Map.0 shards and 3,934 unique blobs. Its 5,000 unique keyed tuples are 4,984 undirected pairs at 865 locations. No 5,000 limit occurs in the exporter, extraction, encoding or fold. No recorded pair crosses sides. This checks the exported keyed edges, without assuming unrecorded routes are absent. Value.h byte 6021 (`*this == user_iterator_impl()`) contributes eight candidates. Its connected component has 711 units with no direct pin. The path via MaybeAlign equality reaches 1,176 units, overlapping other paths. Removing one witness cannot establish that these units move.

R1 moved 1,722. The two round-6 overlays have identical files, spans and obligations after normalizing the redacted paths and excluding parent EditSet IDs and trailers. All 23 R2 certificate ranges join the published R1 edits. Eight guard pins include unlockFile, which also has an ordinary lookup pin. Round 6 took 33 more ordinary pins and round 7 one unnamed-view pin. R2 gained ExpectedHolder, for a net loss of 54.

## Separate placement investigation

The -224 run on Slip `21b0e2774` and Kiln `371e4fb03` has an earlier [round-one census](https://github.com/christopherfretz/slip/tree/72c23dc55c0410f451ff568adcaef9cb4b9cf36c). Of 2,212 refused queries, 1,704 first encounter gtest-port.h:830 A5 (GTEST_API_ and visibility), including 435 edit and 1,269 fact queries across 107 observers. All 1,704 diagnostic verdicts agree with Kiln. Reserve this for Kiln -1793 R4. Compiler.h:256 contributes 117 first hits for -1787. All 190 DataTypes.h:76 first hits are fact queries where the diagnostic disagrees with Kiln. Check -1788's terminal-guard evidence before attributing them. No gains from these groups are included above.

The coordinator reports 1,117 first-round pins and 1,016 final movers. These counts alone cannot isolate A7. A same-pin A7-off round is running. Compare the first adopted key sets, classes and cuts before assigning blame. The later `36b97cbe8` runs are void.

## Reproduction

Use the published [R2 store](https://github.com/christopherfretz/slip/tree/aaa5981f5136ab0bcffb8a58944fb90ea872dbf4/evidence/218-r2-support-store), [R1 store](https://github.com/christopherfretz/slip/tree/d93796918beb07f443088fd2a2aba8bf5cd699cc/evidence/m218s) and [survey.tsv](https://github.com/christopherfretz/slip/blob/263657481dd876ad04f102c06d0743ec52e563a0/evidence/218-stayer-triage/survey.tsv). Extract store-noblobs.tgz into r2store and r1store under the same scratch directory. Place survey.tsv beside those directories. The original survey export used survey.rs on the unsanitized Map.0 store to preserve local-unit digests.

Build sites.rs with Rust 2024 and the measured slip_model debug rlib. Run from this directory with D set to the scratch directory and DEPS and RLIB set to that build's dependency directory and library.

```sh
rustc --edition 2024 sites.rs -L dependency="$DEPS" --extern slip_model="$RLIB" -o "$D/sites"
"$D/sites" "$D"/r1store/migrate-store/edits/*.edts > "$D/geometry1.tsv"
"$D/sites" "$D"/r2store/migrate-store/edits/*.edts > "$D/geometry.tsv"
python3 triage.py "$D"
```
