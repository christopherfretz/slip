# Fresh-name checks on three GNU++23 renames

UP-FRONT PASS TOOL (`work/wp-948-fresh-name-rule` `3ed9a6794f95`, UNLANDED AND IN WORK), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`, rename facts reported by `slip rename`.

**N2 held for all 17 refused readers in both measured renames.** With
N3 supplied by the separate Kiln measurement, the rule would release
**16 of 17** for `isDigit` and **16 of 17** for `isHexDigit`.
`CharInfoTest.cpp` would remain refused in each case because the test
macro turns the old spelling into a string.

**The `isASCII` facts were not measured.** This request produced four rules
for the four overloads. The other two produced one rule each.
[The reporting function](https://github.com/christopherfretz/slip/blob/3ed9a6794f959f049cb7ae0d7d57d6a5304b72b5/crates/slip_cli/src/verify_job.rs#L343)
returns `None` unless the rule table has exactly one entry. The JSON
omits `fresh_name` and the text prints no such rows. This leaves the
projection unknown. Measuring a rule covering
all four overloads requires a reporting change.

## Results by rename

All three runs refused the same 17 readers as before. The other 87 were
unchanged. The conditions below count readers, with holds / fails in
each pair. All three means N1, N2 and records held in the same reader.
Every such reader also had a positive key count. NA means no report entry.

| Old → new | Refused | Keys > 0 | N1 | N2 | Records | All three |
| --- | --- | --- | --- | --- | --- | --- |
| `isDigit` → `isDigitChar` | 17 | 17 | 17 / 0 | 17 / 0 | 16 / 1 | 16 |
| `isHexDigit` → `isHexDigitChar` | 17 | 17 | 17 / 0 | 17 / 0 | 16 / 1 | 16 |
| `isASCII` → `isASCIIChar` | 17 | NA | NA | NA | NA | NA |

For each single-rule rename, the 17 readers reported 95,120 equal indeterminate
findings altogether. Of these, 763 occurrences remained unwaived under
the current outcome check, all `r3 satisfaction` with cause
`unaccounted substitution/row-unresolved`. The tool exited 1 with
`not_verified` for every request. All spelling checks passed.

## Why one reader remains in each measured rename

The only reported failure reason was `a macro makes a string of the name`.
It occurred once per measured rename, twice overall. These are the names
of tests in `clang/unittests/Basic/CharInfoTest.cpp`. They are arguments
of `TEST` and have an effect independent of the function references.

| Condition | Spelling | Line and column | Readers |
| --- | --- | --- | --- |
| `records` | `isDigit` | `159:20` | 1 |
| `records` | `isHexDigit` | `180:20` | 1 |

The [summary](summary.tsv) includes the three counts for names that
never reached the parser. There were zero skipped groups and zero
unexpanded macro bodies in both measured requests. Only `isDigit` had
dropped arguments, both in `Diagnostic.cpp`. They did not block that
reader.

## Fixed meanings

N3 was `unknown` in all 34 reported entries. I ran the example below in
a separate checkout of Kiln `ext/wp-6890` at
`1bc9cf1f66a88f3be4747776db877f56af263b99` (unreviewed), on aarch64.
All [six sets](fixed-names.tsv) were empty. The table takes a conservative
union of builtins and predefined macros. The grammar uses GNU++23,
compatibility level 22, char8 enabled and contracts disabled.

```rust
use kiln_lex::Std;
use kiln_parse::{ParseOptions, fixed_names::classify};
fn main() {
    let opts = ParseOptions { std: Std::Cxx23, c: None, gnu: true, clang_compat: 22,
        exceptions: false, rtti: false, gnu_lib_builtins: true, ..ParseOptions::default() };
    for s in ["isDigit", "isDigitChar", "isHexDigit", "isHexDigitChar", "isASCII", "isASCIIChar"] {
        println!("{s}\t{:?}", classify(s, &opts));
    }
}
```

## Time and memory

| Rename | Wall s | Earlier wall s | Change | Peak GiB | Earlier peak GiB | CPU s | Earlier CPU s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `isDigit` | 241.53 | 236.74 | +2.0% | 6.18 | 8.22 | 954.18 | 935.38 |
| `isHexDigit` | 234.60 | 232.64 | +0.8% | 6.69 | 8.24 | 928.13 | 920.27 |
| `isASCII` | 225.05 | 226.02 | -0.4% | 6.60 | 8.35 | 890.24 | 893.55 |

These are single measurements of the rename command, excluding plan
creation. `VerifyWalk::judge` passes the live image unit to
`fresh_name::facts`. It reuses the parse. The elapsed times are consistent
with that implementation. They cannot isolate the cost of the facts
from other revision and run differences.

The [timing table](timing.tsv) gives initial usage and process peaks as
well. Pool peaks are minute samples of memory.current less inactive
file cache in the shared 16 GiB pool. Starting pool use was lower in
this measurement. The smaller pool peaks alone do not establish a
reduction in memory use.

## What was measured

The tool is Slip `3ed9a6794f959f049cb7ae0d7d57d6a5304b72b5` with Kiln
`10fb7ab215fa`. This revision reports the facts and releases no reader
on their strength. The projected releases above apply to the verify
decision. They do not establish that a rename can be written.

I used the [previous rename experiment](../up-front-2/REPORT.md)’s
independent stand-in copy and its 104 GNU++23 commands. Each request
used a fresh store and a fresh `slip plan --closed-world`. I passed the
plan to `slip rename` with `--kind function --dependent offer --report`,
the same 318 owned paths, 100,000 findings and locations, four workers
and a 9 GiB budget. No request used `--write`. I checked all 318 files
before and after each run and checked the originals separately.

The [per-reader table](readers.tsv) lists every refused reader and
uses the JSON `fresh_name` entries where present. `keys` counts the comparison’s findings when they are
all equal, indeterminate substitution keys. It is distinct from the
subset that the outcome check would leave unwaived. Zero disqualifies
a reader. N1 checks the new spelling against the edits. N2 checks
the remaining old spelling for dependence, missing entities and
declarations in templates. The records check covers additional uses
such as directives and macros. The [failure table](failures.tsv)
counts the first reported failure of each condition in each reader,
grouped by reason, name and place. Skipped groups, unexpanded macro
bodies and dropped arguments count occurrences outside the parse.

The plans reported `closed_world: true` and the native rename checks
reported `closed_world_effective: false` as before. I matched the
reader identities against the previous JSON reports and checked all
34 fresh-name entries against their text output.
