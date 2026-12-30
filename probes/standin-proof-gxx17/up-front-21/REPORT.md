zero stays: proposed 861 of 861; readers accepted 104 of 104; published y; builds y, links y, tests 81 of 84 (baseline 81, 3 skipped); turns 1; renames by Slip 4 (refused 0); hand edits 0 (places 0); tool defects sidestepped 0; gaps recorded 0; decided by records / digest / over the records 0/104/3; time 771.02 s, peak 10.74 GiB

## From four stays to four renames

This measures Clang Basic moving into the full LLVM namespace. Slip main
`fb482c4658b6051a7d47bafc53926a5aeb4f937a` used Kiln
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222`. The supplied closed world
has 104 readers and 318 owned files, with g++ 13.3, libstdc++ 13,
`-std=gnu++23` and `-DNDEBUG`.

[Run 20](../up-front-20/RESULT.md) repeated the previous measurement with
the [original four collision holds](../up-front-1/REPORT.md). It did
not attempt a rename. LLVM already declares `TargetOptions` in
`llvm/Target/TargetOptions.h:135` and `isDigit(char)`, `isHexDigit(char)`
and `isASCII(char)` in `llvm/ADT/StringExtras.h:105,108,124`. The class
and the ASCII signature collide directly. Clang's two digit functions
take `unsigned char`, so moving them unchanged would combine overload
sets. The old policy kept just the `char` overload of `isASCII`. The
rename covers all four overloads together.

A [separate earlier rename trial](../up-front-8/RESULT.md) wrote
`TargetOptionsClang`. It refused the three function renames with
`a macro makes a string of the name` at the GoogleTest names in
`CharInfoTest.cpp`. Those names stayed intact here.

## Preparation

On a copy of the unmoved input, each rename used a fresh plan and store
following the public kit at `30047f73e9ff`. Each final rename diff was
checked for identifier substitutions only and committed separately
on the copy. The steps file records those completed renames.

```bash
slip plan --closed-world --db "$db" --store "$store" > "$planfile"
plan=$(awk '$1=="plan"{print $2}' "$planfile")
slip rename --from "clang::$name" --to "${name}_clang" --kind "$kind" \
  --free-in llvm --write --plan "$plan" --store "$store" "${owned[@]}" \
  --report "$report" --findings 100000 --locate 100000 --memory 9G "${extra[@]}"
```

| Old name in Clang | New identifier | Kind | Judged edits | Unjudged edits | Files |
|---|---|---|---:|---:|---:|
| `TargetOptions` | `TargetOptions_clang` | class | 137 | 0 | 38 |
| `isASCII` | `isASCII_clang` | function | 26 | 0 | 3 |
| `isDigit` | `isDigit_clang` | function | 24 | 2 | 9 |
| `isHexDigit` | `isHexDigit_clang` | function | 20 | 0 | 4 |

Together these changed 209 places in 48 distinct files.

The four committed renames took five successful invocations. By default
`isDigit` changed 24 places and left two `dropped_argument` calls inside
assertions in `Diagnostic.cpp:921,929`. A single syntax check with
assertions enabled on that intermediate tree found the old name
undeclared at line 921. That configuration lies outside the database and
is excluded from the figures. I reversed the default diff and repeated
the rename with `extra=(--write-unjudged)`. I checked both resulting
calls in the source. The other requests used an empty `extra` array.

Each function rename left one `made_operand` in `CharInfoTest.cpp`
(lines 42, 159 and 180). These are the test names. Each committed
preparation built, linked and matched the baseline by test name and
outcome before the next step.

## Migration

The command, database and compiler wrapper matched run 20 after path
substitution. Slip checked all four `rename` lines. The steps file had
zero stays and zero waivers. With `--judged-control --closed-world
--outcome-digest only`, Slip moved 861 of 861 owned declarations, up
from 857. It added no aliases. The first turn completed in one round
with two judgments, exit 0 and `refusal_free`. No compiler comparison
was requested. There were no conflicts, gap roots, manual changes or
tool workarounds to record.

| Records verdict | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| Accepted | 5 | 0 | 0 | 0 |
| Undecided | 94 | 5 | 0 | 0 |
| Refused | 0 | 0 | 0 | 0 |

As in run 20, the headline counts records alone and then all digest
decisions. The 104 digest decisions comprise 99 equal and 5 equal in
core for `spelled_text`. Three of the five overruled records. No
`name_text` waiver was used.

| Reader | Stringized text rows | Overruled record rows |
|---|---:|---:|
| CharInfoTest.cpp | 19 | 0 |
| DarwinSDKInfoTest.cpp | 7 | 0 |
| DiagnosticTest.cpp | 1 | 150 |
| SarifTest.cpp | 1 | 141 |
| SourceManagerTest.cpp | 5 | 232 |

The raw fields `decided_by_records=99`, `decided_by_digest=99`,
`decided_by_digest_over_records=3` and `not_decided=2` overlap. As in
run 20, the log also says `judged control: rejected`. The final
publication check lists zero rejected, missing or unverified readers.
The headline follows `front_end_reading_only=104` and
`decided_by_digest_as`.

## Published image

Patch SHA-256 `994d7e148da26f1b178e8a918a5c73f5dd3bf17b6dc2d14549d7338c9961fb46`.
The patch applied with zero fuzz to a separate copy of the renamed
tree, changing 261 files. All 265 overlay files matched byte for byte.
The 104 GNU++23 commands rebuilt every reader with g++ 13.3, omitting
the front-end-only GCC installation hint. The recorded link commands
rebuilt clangSupport, clangBasic and clangLex and linked BasicTests.
The test list and all 84 outcomes matched the unmoved baseline by name.
Both had 81 passes, no failures and the same three skips.

- `SarifDocumentWriterTest.addingResultsWillCrashIfThereIsNoRun`
- `SarifDocumentWriterTest.settingInvalidRankWillCrash`
- `SarifDocumentWriterTest.creatingResultWithDisabledRuleWillCrash`

## Measurement

The headline measures the migration alone, using four workers, a 9 GiB
engine budget and a fresh store. The peak is the largest one-minute
sample of shared pool usage less inactive file pages. The five prior
rename invocations took 256.01, 232.93, 244.18, 264.10 and 239.67 seconds
respectively, in table order with the default `isDigit` attempt first.
Preparation, rebuilds, linking and tests are outside the headline time.
