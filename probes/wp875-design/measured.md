# Measured after the design: what the rows of run 2 are

Source: `probes/standin-proof-gxx17`, `run-2/causes.md`, sections F1 to F4 at `ea1ce2e806cc`. Readings and
single-reader replays on the kept stores of run 2 (clang `Basic` into the full `llvm` namespace, 104 readers,
g++ 13.3, gnu++17, closed world, judged engine). No migration and no compiler comparison was run for it.

## What it closes in the design's section 0

- Item 1 (were the sets admitted): YES. For all eight named rows, the seven `changed` rows of the four readers
  that have nothing else, and the four other rows in edited files: both images have a relaxed unit, the
  `relaxed` digests are equal over all 32 bytes, site counts and kinds are equal, every site is a set, no
  differing site has `keep`, the namespace and payload checks pass. Only `differing_elems_pass` refuses: a
  gained element of class 4 (`SCOPED_STAYER`) in the destination's headers, a lost element of class 4 or 3
  (`SCOPED_NON_MOVING`) on a stayed owned template. Work item A0 is done; the unit still prints the counters
  on its test A1.
- The judge runs verify with `strict_patterns: true`, which withholds the closed-world ownership exemption in
  `verify_pass`. All figures are under that setting. The rule must hold under it; the setting does not change.
- Item 4, `IdentifierInfo::isStr`: the count after the `IntegerLiteral` is the operator set of
  `memcmp(...) == 0` (8 -> 24: 17 gained, 1 lost; the loss refuses first). It is a set site: test A8 states it.
- Item 4, the four other rows in edited files (`printModuleId`, `likelyhasbetween`, the two
  `PartialDiagnostic::operator<<`): lookup sets, equal relaxed digests, losses of class 4 only.
- Item 4, the using-directive pairs: all 49 formed and the front end answered `Clear`
  (`verify.findings.nominations_clear`). They are listed in the blame of a reader that is refused for
  something else, because the list of a refused reader's findings includes cleared removals and additions.
  UNIT B2 IS NOT NEEDED. Left for the engine's hold unit: a cleared pair is not a cause.

## What the rule reaches, and what it does not

Of the 51 readers refused by `changed` findings at judgment 20: 21 have only rows the rule covers and cleared
directive pairs (the 4 with nothing else, and 17 of the 47; their 66 rows have 82 differing set sites, all
gains of class 4, with no selection row on either side). This counts readers that meet the row conditions; it
predicts neither equal machine code nor a number of moves.

The other 30 each have rows the rule does not reach, and they stay `changed` and refuse:

| Rows among the 47 | Readers | Rows or pairs |
|---|---:|---:|
| only the element check refuses (the rule) | 47 | 3,314 |
| both relaxed units, unequal `relaxed` (already in `frame`) | 30 | 167 |
| no relaxed unit on either side | 30 | 49 |
| static assertion pairs (design B1) | 30 | 61 |
| using directive, paired and `Clear` | 39 | 49 |

- Unequal frames (STLExtras.h 110, DenseMap.h 28, StringMap.h 22, HashBuilder.h 4, SmallPtrSet.h 2,
  MapVector.h 1): at least one cause is a dependent range-for, whose candidate list `stmt::range_for` writes
  with `write_refs_sorted`, outside the expression set join (`is_contained`, STLExtras.h:1894: `declarations`
  0 -> 5). Whether all 167 are of that kind is being read.
- No relaxed unit: 31 are the class that holds an assertion (its declaration list names the assertion's
  content key); 18 are in PagedVector.h, SetVector.h and StringSet.h and are not explained yet.

Unit A counts these holds as `verify.relaxed.refused.digest` and `.no_unit`. Nothing is defined for them
until the second reading says what differs.
