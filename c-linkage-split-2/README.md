# A C-linkage definition split by a move, two more ways

A read-only header declares an `extern "C"` function in the root and has a template that calls it. `b.cpp`, owned, defines the function. The run moves the definition to the new namespace; the declaration cannot move. As in `probes/c-linkage-constexpr-split`, clang++ takes the definition for both declarations. g++ takes the one that the template finds as not defined `constexpr`, and overload resolution takes the other `pick`. (The cause is read from the values, not traced.)

- `ordinary-mode-41-42`: `m.cpp` names the function inside a function that stays in the root for its own reason. Nothing holds the C-linkage definition in `b.cpp`. **Published `verified` by the ordinary mode, without site ladders.** No overload is needed.
- `ladders-using-71-72`: the read-only header names the function through `using in::hv;`. The ordinary mode stops (`unit_unknown`) and publishes nothing. The run with `--site-ladders --judge-rounds 10` publishes `verified`.
- The two controls are the same programs with a function that is not `constexpr` and is only called: right with both compilers.

Exit codes, the same at C++20 and C++23. Measured at 3d68afcb99, and the same at 48cf25e600. The verdict is that of `slip verify` on the whole published image.

| program | mode | verdict | clang++ 19 before, after | g++ 14 before, after |
|---|---|---|---|---|
| `ordinary-mode-41-42` | ordinary | `verified` | 41, 41 | 41, **42** |
| `ordinary-mode-41-42` | site ladders | `verified` | 41, 41 | 41, **42** |
| `ordinary-mode-control` | ordinary | `verified` | 14, 14 | 14, 14 |
| `ordinary-mode-control` | site ladders | `verified` | 14, 14 | 14, 14 |
| `ladders-using-71-72` | ordinary | stops, nothing published | 71, - | 71, - |
| `ladders-using-71-72` | site ladders | `verified` | 71, 71 | 71, **72** |
| `ladders-using-control` | ordinary | stops, nothing published | 74, - | 74, - |
| `ladders-using-control` | site ladders | `verified` | 74, 74 | 74, 74 |

With a definition that is `inline`, or whose value is an array bound in `b.cpp`, the g++ image does not link.

Run (`cdb.json` lists `before/m.cpp` and `before/b.cpp` with `clang++-19 -std=c++20 -Ibefore`; add `--site-ladders --judge-rounds 10` for the ladders):

    sh run.sh                     # each program before and after, both compilers, C++20 and C++23
    slip migrate run --closed-world --db cdb.json --from legacy --to acme -j 1 \
      --owned before --readonly before/dep --store st --patch out.patch

`published.patch` is the edit of that run at C++20: ordinary mode for the first two programs, site ladders for the last two.
