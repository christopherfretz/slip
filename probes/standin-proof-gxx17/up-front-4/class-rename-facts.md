# Fresh-name checks for the TargetOptions class rename

UP-FRONT PASS TOOL (local merge of `work/wp-948-fresh-name-rule` `30b08d9f30e9` and `work/wp-944-rename-class` `73933e5774f5`, UNLANDED, MERGE UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, `-DNDEBUG`, class rename by `slip rename`.

**Slip reported facts for all 41 refused readers. The rule would
release 0 of 41.** Every reader passed N1 and N2. Both class spellings
passed the separate N3 check. Every reader failed `records` because
the old name occurs in the same quoted include path.

| Readers | Positive keys | N1 holds | N2 holds | N3 holds | Records hold | Would release |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 41 | 41 | 41 | 41 | 41 | 0 | 0 |

The [per-reader table](class-readers.tsv) gives all four checks, the
key count and the first failing name, reason and place for each reader.
I checked all 41 entries against the text report. Slip returned
`unknown` for N3. With the [same parse options as before](REPORT.md),
Kiln `1bc9cf1f66a8` returned `{}` for both `TargetOptions` and
`TargetOptionsClang`.

## Why all 41 fail

The first failure always says `a directive names it` for `TargetOptions`.
I inspected the 27 distinct sites. All point to column 10, the opening
quote of the middle line here in `clang/include/clang/Basic/TargetInfo.h`
(lines 23–25).

```cpp
#include "clang/Basic/TargetCXXABI.h"
#include "clang/Basic/TargetOptions.h"
#include "llvm/ADT/APFloat.h"
```

That site accounts for 15 readers. Another 25 first cite the same
include in 25 different headers under `clang/lib/Basic/Targets/`.
The last cites `clang/unittests/Basic/SourceManagerTest.cpp:15:10`.

The records check treats part of a filename as the class name.
[`lex`](https://github.com/christopherfretz/slip/blob/30b08d9f30e9f9c86a8f523e5be4cd4040e4ac44/crates/slip_kiln/src/fresh_name.rs#L405-L434)
records a string literal at its opening quote when its text contains
the spelling. [`written`](https://github.com/christopherfretz/slip/blob/30b08d9f30e9f9c86a8f523e5be4cd4040e4ac44/crates/slip_kiln/src/fresh_name.rs#L279-L316)
checks those literals for directive use before it applies the header
name exclusion to identifier tokens. The class rename leaves the
filename unchanged. No reader reported skipped groups, unexpanded
macro bodies or dropped arguments.

## Verification and cost

The plan, edits, overlay, 41 reader mismatches and all verification
findings matched the previous GNU++23 class run. The edit reached
137 sites in 38 files. All 136 spelling checks passed. The other
63 readers were unchanged. Of 142,741 equal indeterminate occurrences,
957 remained unwaived under `r3 satisfaction` with cause
`unaccounted substitution/row-unresolved`. The tool returned
`not_verified` and produced no patch.

The run took **264.51 s**. The shared pool started at 7.26 GiB and
peaked at **12.57 GiB**. At that sample, the combined resident sizes
of Slip and its workers were 1.87 GiB. Their largest combined sample
across the run was 2.81 GiB, measured once per second.

## Method

I merged the [class rename](class-rename.md) head
`73933e5774f522c463c5e570cbb7ca8dadf79f0b` into the
[recount](recount.md) head `30b08d9f30e9f9c86a8f523e5be4cd4040e4ac44`
in a disposable checkout. Git merged them without conflicts. The merged
tree was `3f15852dbfbc5ea6ecccf1d591028099a6040629`, with Kiln
`10fb7ab215fa`. I built the release executable locally and kept the
merge unpublished.

I used the same 104 GNU++23 commands and 318 owned paths as in the
class measurement. A fresh store held the closed-world plan and the
result of `slip rename --from clang::TargetOptions --to TargetOptionsClang
--kind class --dependent offer` with `--report` and `--patch`.
I used four workers, a 9 GiB budget and no `--write`. Wall time covers
the rename command. Pool memory is the largest one-minute sample of
shared usage less inactive file cache, out of 16 GiB.
