# A name in a macro body that only argument-dependent lookup finds

`TAKE(legacy::Arg{1})` expands to `take(legacy::Arg{1})`. The policy keeps
`legacy::Arg`, and `legacy::take` moves. After the move the argument no longer
leads to `take`, so the unit does not compile. The name needs a qualifier or a
new declaration, and the judged control proposes neither. `legacy::beside`, in
the same unit, and `legacy::other`, in another file, have nothing to do with it.
They show what else is lost.

| Directory | What it is |
|---|---|
| `src` | the program: `t.h` with the macro, `m.cpp`, `b.cpp` |
| `direct` | the same without the macro: `m.cpp` writes `take(...)` itself |
| `own-file` | the same with `take` in `m.cpp` instead of the header |
| `images/qualified` | right image of `src` by hand: the macro says `::acme::take(E)` |
| `images/using` | right image by hand: `namespace legacy { using ::acme::take; }` |
| `images/stays` | right image by hand: `take` stays, the other two move |

`values.sh` builds, links and runs all six with g++ 13, g++ 14 and clang++ 19 at
C++17, C++20 and C++23, without `-w`. All 54 programs build without a
warning and return 16.

## Runs

`--from legacy --to acme`, policy `stay legacy::Arg`, three functions that could
move. Each result is the same at C++17, C++20 and C++23. Every published image
returns 16 with the three compilers. "Main" is the binary of commit
`cbc65175bf`; main at `d3d85feea7` adds only #456 to it, and was not built. "WP-610" is
`c7c9b70f68`, which holds `d3d85feea7`, and it gives the same results as main in each row where both ran.
"WP-636" is the unmerged branch at `a571e1fb60`.

| Program | Binary | Mode | Stop | Patch | Functions that move |
|---|---|---|---|---|---|
| `src` | main, WP-610 | `--judged-control --judge-rounds 40` | `rejected` | empty | none |
| `src` | main, WP-610 | `--site-ladders --judge-rounds 10` | `refusal_free` | `b.cpp` | `other` |
| `src` | main, WP-610 | neither (`--judge-rounds 10`) | `refusal_free` | `b.cpp`, `m.cpp` | `other`, `beside` |
| `src` | WP-636 | judged control | `rejected` | empty | none |
| `src`, `policy-both` | main, WP-610 | judged control | `refusal_free` | `b.cpp`, `m.cpp` | `other`, `beside` |
| `direct` | main, WP-610 | judged control | `rejected` | empty | none |
| `direct` | main, WP-610 | site ladders | `refusal_free` | all three files | `other`, `beside`, `take` |
| `own-file` | main | judged control | `rejected` | empty | none |
| `own-file` | WP-636 | judged control | `refusal_free` | `b.cpp` | `other` |

`policy-both` also says `stay legacy::take(legacy::Arg)`.

## What refuses

1. The reader of `m.cpp` is rejected: `use of undeclared identifier 'take'`,
   with the caret in the macro body. The site of the name has the class
   `unedited` and no candidate. The error is blamed on no site
   (`unattributed`), so the control has nothing to propose and stops after one
   judgment.
2. The ladders also find nothing for `src`, and withdraw `m.cpp` and `t.h`. In
   `direct` the error is blamed on the site (`unedited`), and the ladders add
   `namespace legacy { using ::acme::take; }`, the declaration of
   `images/using`.
3. The ordinary loop never meets the error. Its fold rule S4 (`adl:h_ro`) keeps
   `take` because `legacy::Arg` stays.
4. Nothing refuses after that: `slip verify` accepts all three images that were
   written by hand (`verdict verified`, no finding) at the three standards, with
   main and with WP-610. The declaration names what stays and, for
   `images/using`, the two new records as `placed` (`verify.sh`).

WP-636 holds back the movers of the rejected unit's own file. In `src` that is
`beside`. `take` lies in the header, so it still moves, `m.cpp` is rejected
again, and the run ends without a patch. In `own-file` the same step also holds
`take`, and the run publishes `b.cpp`. The rows of `policy-both` show that `src`
needs the stay of `take`, the entity that the rejected name denotes. That is
the proposal WP-694 is to make.

## To run it

    bash values.sh
    bash run.sh <slip> <new scratch dir> main src
    bash run.sh <slip> <new scratch dir> main src policy-both
    bash run.sh <slip> <new scratch dir> main direct
    bash run.sh <slip> <new scratch dir> main own-file
    bash verify.sh <slip> <new scratch dir>
