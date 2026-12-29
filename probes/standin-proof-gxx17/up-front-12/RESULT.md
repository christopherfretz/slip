gnu++23 — 98 equal / 5 equal in core / 0 different / 1 unknown of 104, compiled 103 equal / 1 different, FALSE EQUAL 0, proposed 857/861, accepted 103/104, `decided_by_digest` 98, 1745.51 s wall, 9.35 GiB sampled pool peak.

# Stand-in digest run 7

These measurements compare two development builds. A matching digest on this input does not prove equivalence.

The recorded standard was `gnu++23` in [run 4](../up-front-9/RESULT.md), `gnu++23` in [run 5](../up-front-10/RESULT.md) and `gnu++23` in [run 6](../up-front-11/RESULT.md).

Slip `df3fdab9ce25410becbc3d2bd7a762c45a1fff83` differs from run 6 (`5265c1909b38cb26c37dcaa736563b694e905f4f`) only in its Kiln pin. The fetched tip of `integration/digest` was `fc50b3ff164acfdef23cca74e760acf6ab314db7`. No Slip adaptation was required.

The closed-world move from `clang` into the full `llvm` destination used the same 104 commands in `db23-b.json`, g++ 13.3.0, the same compiler wrapper, 318 owned files and four declared stays. The run used a fresh store and two workers with `--outcome-digest first --cross-check-compiled`. The comparison uses the second judgment of the first plan.

## Reader verdicts

All 104 [readers](readers.tsv) retained their run 6 digest and compiled verdicts. The raw digest table matches the [run 6 sequence audit](../up-front-11/order-states.tsv) reader for reader. That audit found 103 equal sequences and one refused move. No new unknown appeared, so no reader reported a change in declaration order as a new reason for uncertainty.

## Records alone

| Records | Equal | Equal in core | Different | Unknown | Total |
|---|---:|---:|---:|---:|---:|
| accepted | 5 | 0 | 0 | 0 | 5 |
| undecided | 93 | 5 | 0 | 1 | 99 |
| refused | 0 | 0 | 0 | 0 | 0 |

## Core components

| Reader | Position | Name text | Spelled text | Initialization order | Same counts as run 6 |
|---|---:|---:|---:|---:|---|
| `CharInfoTest.cpp` | 0 | 0 | 16 | 0 | yes |
| `DarwinSDKInfoTest.cpp` | 0 | 0 | 7 | 0 | yes |
| `DiagnosticTest.cpp` | 0 | 0 | 1 | 0 | yes |
| `SarifTest.cpp` | 0 | 0 | 1 | 0 | yes |
| `SourceManagerTest.cpp` | 0 | 0 | 5 | 0 | yes |

All 30 listed core rows matched run 6 exactly. Each differed only in `spelled_text`.

## Refused move and compiled comparison

The front end again refused to move `clang::operator==` in `SourceManager.cpp` with `DestinationAmbiguous`. It encountered the hidden friend of `llvm::DenseMapIterator<clang::FileID, Entry>` shown in the [run 6 reduction](../up-front-11/local-friend.cpp). This left the digest unknown. The compiled comparison accepted that reader.

The only compiled difference was in `SourceManagerTest.cpp`, equal in core. The first changed instruction in `isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody` used `adrp x24` in place of `adrp x25` for the same `TrivialModuleLoader` vtable reference. The five spelling differences belong to other test bodies. This reader was refused.

## Measurement

The peak is shared pool memory less inactive file pages, sampled once per minute. The source tree matched its pre-run snapshot after the comparison.

The run consumed 3,458.00 CPU seconds and returned all 16 slots. All 104 images parsed without errors. All 265 overlay paths matched the retained run 5 image byte for byte, as in run 6. The run exited with status 1 after two judgments and published no migration. All 239 gaps belonged to `SourceManagerTest.cpp`.
