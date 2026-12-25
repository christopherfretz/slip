# Results that figures rest on, 2026-12-24

Never reviewed or merged. Each figure with the build that made it and the command that makes it again. The tools are on the branch
`wip/implementer-tools` (`tools/`). "Trial build" means a throwaway build on a public `wip/` branch, not a proposed change.

| directory | figure | build | command |
|---|---|---|---|
| `closure/` | closure run at C++23 with the comparison of what the compiler emits | `wip/trial-closure-compare` 68c57c4e22 (first run: 0a96cc0d5e) | in the file |
| `cxx26-tree/` | all but nine names move, `big` and `big-noalias` | `wip/trial-cxx26-tree` 52b7995fdf | `python3 tools/compare/cxx26-tree.py --slip <slip> --new-gcc $GCC16/usr/local --new-cxx $GCC16/g++-16 --compare tools/compare --work <empty dir> big big-noalias` |
| `headers/` | one header and one struct: 106 of 116 move at `22-16-26`, 107 at `22-16-23`, all at libstdc++ 13 | a trial tool, today `wip/tool-f4` is its successor | `python3 tools/header-sweep/sweep.py <label> <slip> <row> all eng`, one file per row |
| `wp782-wp730/` | template lookups that gain or lose, and dependent `static_assert` members | `wip/730-state`, `wip/782-state` | `python3 sa.py run <slip> <label> eng\|lad\|ord` (`CW=1` for the closed world; `inj.py`, `opr.py` the same way); `python3 st782.py <old slip> <new slip> <dir>` for the store check |
| `wp783/` | using-declarations that a read-only macro writes; a kept using-directive | `wip/783-state`, `wip/tool-f4` | `vp12.py`, `progs4.py`; `store.py`, `stage.py` for the store check with two builds |
| `wp777/` | programs that change with the full spelling of a kept name | `wip/777-state-2` | lists and programs; `mut.py` has the mutants |
| `wp713/` | programs for the second part of the comparison of emitted code | none yet | text |
| `pr-texts/` | descriptions of pull requests that are not open yet, or not updated yet, with their open marks (`@...@`, `TO FILL`) | the `wip/<number>-state` branches | |

In `headers/22-16-26.txt`: `hazard_pointer`, `rcu` and `linalg` do not compile alone; `generator`, `queue`, `ranges`, `regex`, `stack` and
`flat_map` are refused; `simd` ends with a fold error.

`WORKTREE` and `TARGET_DIR` in `wp777/mut.py` are to be filled in. The scripts name a compiler `g++-13`, `clang++-19` and, for some, directories relative to themselves. They were written for one use.
