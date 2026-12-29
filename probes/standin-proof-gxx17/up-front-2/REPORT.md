UP-FRONT PASS TOOL (`proof/run7` `00b31e18e13c`, UNLANDED AND IN REWORK), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`, collisions resolved by `slip rename`.

# Resolving collisions with native rename

## Result

**Slip wrote none of the three renames.** It spelled every proposed
edit and refused each write because it could not verify 17 readers.
All 763 blocking occurrences had equal source and image row digests.
Every one also appeared in the same reader in the
[previous pass](../up-front-1/REPORT.md), where compiled comparison
accepted that reader. No source file changed.

## Method

I made an independent working copy of the stand-in and checked all
318 owned files against their original hashes and timestamps. The three
requested identifiers occurred nowhere in the copied sources or build
tree or in the 924 files read by the earlier pass. Only Slip could write
source files. Each request saw the tree left by the previous request.

I built a fresh closed-world plan for each request from the same 104
GNU++23 commands, using `slip plan --closed-world` and passing the
result to `slip rename --plan`. The rename command has no direct
closed-world flag or compiled comparison. Its check sets the declared
premise but does not request the pattern relaxation
(`transform/check.rs`, `set_pattern_premise`). The native reports
therefore say `closed_world: true` and `closed_world_effective: false`.
I used `--kind function --dependent offer --write --report`, with all
318 paths owned, the rest read-only, no override flags, four workers
and a 9 GiB engine budget. Each request had its own store. Pool peaks
are minute samples of memory.current less inactive file cache.

## Step 1 · Rename requests

The [candidate sites](candidates.tsv) show the location and kind of every
proposed edit. The three edit sets contain 70 places in ten distinct
files. All six declaration pieces were literal and all 64 references
were spelled. `--dependent offer` produced zero dependent pieces and
zero instance offers. No edit set had a contested or unresolved place.

All three requests exited 1 in state `not_verified`. Each checked
104 readers. The accepted readers were unchanged. No affected reader
passed native verification and no spelling check failed. Each link
below opens the corresponding rename report.

| Request | Overloads | Proposed places / files | Spellings passed | Accepted / refused | String markers | Wall s | Peak GiB |
|---|---:|---:|---:|---:|---:|---:|---:|
| [isDigit](isDigit.txt) | 1 | 24 / 9 | 23 | 87 / 17 | 13 | 236.74 | 8.22 |
| [isHexDigit](isHexDigit.txt) | 1 | 20 / 4 | 19 | 87 / 17 | 13 | 232.64 | 8.24 |
| [isASCII](isASCII.txt) | 4 | 26 / 3 | 22 | 87 / 17 | 8 | 226.02 | 8.35 |

### P · Constraint satisfaction remained undecided

The native checker refused the writes at the verification step. The only
unwaived cause in each affected reader was R3, `satisfaction`,
`unaccounted substitution/row-unresolved`. The reported row digests
were equal on both sides. For example, libstdc++ 13's `compare:529:15`
records the satisfaction of `std::__detail::__3way_builtin_ptr_cmp` for
two pointers to const error_category. The records show no changed
overload or missing spelling there. They leave the proof incomplete.

The linked text reports preserve the result, the write refusal, every
reader mismatch and every residue line, with paths relative to the copy.
The row table gives every unwaived key, its location, the wording of
the finding, the shared digest and every reader that reported it.
A reader can report many keys. The other indeterminate findings were
waived. Printed test arguments changed in the proposed images, as shown
by the reports' string markers, without adding another refusal cause.

All three requests produced the same [61 unwaived keys](rename-rows.tsv)
with 763 occurrences in the same 17 readers, out of 95,120 findings per
request. I matched each key to the individual verify shards and checked
that every finding in those readers had equal source and image digests.

### Residue

Slip reported five `not_compiled` places. It reported zero dependent
and zero not-planned residues. The mismatch count above was the stated
reason for refusing each write.

| Rename | Place | Class | Reading |
|---|---|---|---|
| isDigit | Diagnostic.cpp:921:12 | S | `assert(isDigit(*DiagStr) …)` is disabled under NDEBUG. A complete rename would spell `isDigitChar` there. |
| isDigit | Diagnostic.cpp:929:33 | S | The disabled assertion also calls `isDigit(*(DiagStr + 1))`. It needs the same spelling. |
| isDigit | CharInfoTest.cpp:159:20 | P | `TEST(CharInfoTest, isDigit)` names a test, not a reference to the function. |
| isHexDigit | CharInfoTest.cpp:180:20 | P | `TEST(CharInfoTest, isHexDigit)` is a test label too. |
| isASCII | CharInfoTest.cpp:42:20 | P | `TEST(CharInfoTest, isASCII)` is also a test label. |

The two assertion calls are a gap in coverage outside this configuration.
The three test labels are lexical matches that need no function rename.
I made no manual edits and used no partial-write or residue exception.

## Comparison with the first up-front pass

For each rename I decoded the verify shards, selected the keys in the
report's unwaived R3 satisfaction groups and checked that each reader's
key count matched its report. I compared the two full digests in every
finding, then compared the three resulting key, place, digest and reader
tables byte for byte. The tables matched.

I then joined the earlier pass's second judgment by main file and key,
selecting readers that verify left undecided and the compiler accepted.
All 17 readers and 61 keys were present. All 763 reader-key pairs matched
and retained the same digest on both sides in both experiments. The
[last columns of the table](rename-rows.tsv) distinguish a key occurring
anywhere in the earlier compiler decisions from the same reader-key pair.
These were different proposed images. The earlier comparison does not
verify the rename candidates.

| Refused reader | R3 keys | Same keys in earlier compiler decision |
|---|---:|---:|
| CharInfo.cpp | 15 | 15 |
| CharInfoTest.cpp | 15 | 15 |
| DependencyDirectivesScanner.cpp | 15 | 15 |
| IdentifierTable.cpp | 15 | 15 |
| TargetInfo.cpp | 15 | 15 |
| HeaderMap.cpp | 55 | 55 |
| Module.cpp | 55 | 55 |
| Diagnostic.cpp | 57 | 57 |
| Lexer.cpp | 57 | 57 |
| LiteralSupport.cpp | 57 | 57 |
| ModuleMap.cpp | 57 | 57 |
| PPExpressions.cpp | 57 | 57 |
| Pragma.cpp | 57 | 57 |
| Preprocessor.cpp | 57 | 57 |
| TokenConcatenation.cpp | 57 | 57 |
| PPDirectives.cpp | 61 | 61 |
| PPMacroExpansion.cpp | 61 | 61 |

An independent rebuild of the unchanged copy completed all 104 commands,
linked the three archives and BasicTests, and matched the reference test
list and outcomes by name (81 passed, three skipped, zero failed).
The follow-up migration was stopped during survey before any judgment.
