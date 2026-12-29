# Fresh-name recount at the updated WP-948 head

UP-FRONT PASS TOOL (`work/wp-948-fresh-name-rule` `30b08d9f30e9`, UNLANDED AND IN WORK), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`, rename facts reported by `slip rename`.

**With the rule, 16 / 16 / 16 of the 17 refused readers would be
released for `isDigit`, `isHexDigit` and `isASCII`, respectively.**
In each case the test macro in `CharInfoTest.cpp` makes a string of
the old name, so that reader fails the records check.

**Changed against step 1** — The four overloads of `isASCII` now give
one set of facts per reader. The stricter N2 check for dependent tokens
written by the rename caused no failures. The other two counts stayed
at 16 of 17.

All three requests still returned `not_verified` with 87 unchanged
readers and 17 mismatches. Each had 763 unwaived satisfaction rows
under `unaccounted substitution/row-unresolved`. The figure above
projects the verification decision only. Residue can still block a write.

## Results by rename

Each pair gives readers passing / failing. N3 comes from the [six fixed-name checks](fixed-names.tsv).

| Old name | Refused | Keys > 0 | N1 | N2 | N3 | Records | Would release | Wall s | Pool GiB |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `isDigit` | 17 | 17 | 17 / 0 | 17 / 0 | 17 / 0 | 16 / 1 | 16 | 240.28 | 8.58 |
| `isHexDigit` | 17 | 17 | 17 / 0 | 17 / 0 | 17 / 0 | 16 / 1 | 16 | 236.97 | 9.32 |
| `isASCII` | 17 | 17 | 17 / 0 | 17 / 0 | 17 / 0 | 16 / 1 | 16 | 228.40 | 9.62 |

## First failures by condition

| Rename | Check | Reason | Name | Place | Readers |
| --- | --- | --- | --- | --- | --- |
| `isDigit` | records | a macro makes a string of the name | `isDigit` | `unittests/Basic/CharInfoTest.cpp:159:20` | 1 |
| `isHexDigit` | records | a macro makes a string of the name | `isHexDigit` | `unittests/Basic/CharInfoTest.cpp:180:20` | 1 |
| `isASCII` | records | a macro makes a string of the name | `isASCII` | `unittests/Basic/CharInfoTest.cpp:42:20` | 1 |

## Coverage and cost

| Rename | Keys | Skipped groups | Unexpanded bodies | Dropped arguments | Step 1 wall s | Step 1 pool GiB | Wall change |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `isDigit` | 95120 | 0 | 0 | 2 | 241.53 | 6.18 | -0.5% |
| `isHexDigit` | 95120 | 0 | 0 | 0 | 234.60 | 6.69 | +1.0% |
| `isASCII` | 95120 | 0 | 0 | 0 | 225.05 | 6.60 | +1.5% |

The [per-reader results](recount-readers.tsv) give every condition, the
first failing name and place, and any other failures in the same reader.
Slip reported N3 as unknown. Kiln at `1bc9cf1f66a8` gave the empty set for
all six spellings. The projection requires positive keys and all four checks.

I used Slip `30b08d9f30e9f9c86a8f523e5be4cd4040e4ac44`, the fetched
tip of `work/wp-948-fresh-name-rule`, with Kiln `10fb7ab215fa`. Each
request repeated the [first measurement](REPORT.md) on its own fresh
plan and store. I checked the JSON against the text for every reader.
The 104 commands, 318 owned file hashes and 17 refused reader identities
matched the first measurement. All three requests used GNU++23 and
omitted `--write`. Peak memory is the largest one-minute sample of
shared pool usage less inactive file cache. Wall time covers rename only.

The pool started at 7.34–7.35 GiB here and at 4.37–4.53 GiB in step 1.
The largest individual process peaked at 1.12–1.24 GiB here and
1.15–1.23 GiB in step 1. Each store contains one map round and one
verification round of 104 readers apiece.
