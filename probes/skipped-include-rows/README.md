# `kiln/skipped-include-rows`: an `#include` in a group that is off

Verify makes the `<order>` unit of a reader indeterminate with the cause
`kiln/skipped-include-rows` when a **read-only** file has a skipped
conditional group that read a command-line `-D` or `-U` and holds an
inclusion directive (`spec/verify.md` §2.1, limit (iii); WP-216).

The rule is one namespace rule, `legacy` to `acme`. `code/` is owned, `dep/`
is read-only. `value` is the exit code of the program, built and run with
Clang 19 before and after the published change (the read-only library is
built again against the changed tree).

- `harmless/`: `dep/dep.h` has `#if DEP_EXTRA`, `#include <typeinfo>`,
  `#endif`, and the command says `-DDEP_EXTRA=0`. The change is right.
- `owned-target/`: the skipped directive names an owned header. The library's
  own source, `dep/dep.cpp`, is built with `-DDEP_USES_OWN=1` and calls
  `legacy::size`. After the move the call takes another overload, so the
  value changes with no diagnostic. The commands of the owned code say
  `-DDEP_USES_OWN=0`, or say nothing.

`run.py` runs every case; `--closed-world` on and off give the same line, and
so do C++17 and C++20. "Refuses the row" is a gate that refuses every reader
that is not accepted; "judged" is `--judged-control`.

| case | value | gate of `main`, ordinary and ladders | refuses the row | judged |
|---|---|---|---|---|
| harmless, `-DDEP_EXTRA=0` | 8 | published, 8, 1 unverified | nothing published | nothing published |
| harmless, no flag | 8 | published, 8, 0 unverified | published, 8 | published, 8 |
| owned, `-D..=0`, `dep.cpp` not in the run | 7 | published, **44**, 1 unverified | nothing published | nothing published |
| owned, no flag, `dep.cpp` not in the run | 7 | published, **44**, 0 unverified | published, **44** | published, **44** |
| owned, `-D..=0`, `dep.cpp` in the run | 7 | nothing published | nothing published | nothing published |

What the table shows:

1. The row says nothing about the reader it stands on: the reader's own
   program is the same in the first two lines. It is about another build of
   the read-only file.
2. When that other build is a reader of the run, its own reading stops the
   change, with or without the row.
3. When it is not, the row stands only if a command of the run happens to
   name the macro. Without the flag the same wrong change is published with 0
   unverified readers (limit (iii) names this).
4. The row stands for `<typeinfo>`, which cannot name owned code. Kiln
   records what a skipped `#include` would find
   (`SkippedIncResolution`, WP-3865); the ownership walk does not read it yet.

```
run.py --work /tmp/w --clang clang++-19 main=path/to/slip
run.py --work /tmp/w --clang clang++-19 --modes judged judged=path/to/slip
```
