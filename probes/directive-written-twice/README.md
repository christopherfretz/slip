# A using directive that is written twice, with one entity that stays

`own/a.cpp` says `using namespace legacy;`, and the file `own/x.inc`, which it
includes, says it again. `legacy::Kept` stays, because a read-only macro opens
its namespace. The destination namespace is open already; empty is enough.

Engine: `--judged-control --judge-rounds 40`. The value of the program is 13
with clang++ 19 and g++ 13, before and in every published image. Each line is
the same at C++17, C++20 and C++23, in the engine and in the ordinary mode.

| build | front end | `empty` | `none` | `nothing-stays` |
|---|---|---|---|---|
| main `daaebf90b6` | `69eb598d4` | nothing published | 13 -> 13 | 13 -> 13 |
| trial (offers a spelling in macro bodies, keeps what a kept text names) | `93c1f65b6` | nothing published | 13 -> 13 | 13 -> 13 |
| main and the same trial | `a6a2e9248a` | **13 -> 13** | 13 -> 13 | 13 -> 13 |

- `empty`: the files as they are here.
- `none`: the destination is not open before the move.
- `nothing-stays`: without `own/keep.h`.

Where nothing is published, the second directive is refused with
`directive_visibility_unknown`, arm `old_leg_unproved`: the front end gives no
answer to what the old name finds at that directive.

    sh run.sh <slip binary> <c++17|c++20|c++23> [empty|none|nothing-stays]
