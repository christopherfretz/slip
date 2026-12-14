# Unrelated mixed macro opening blocks an exact lookup session

Run `legacy` to `acme` on the C++17 compile command for `main.cpp`.
Own only `main.cpp` and `memory.h`, and keep other inputs read-only.
The lookup in `main.cpp` hits the same position-dependent builtin
check as the sibling `position-builtin` reduction.

| Policy | Round-one block result | Exact split spelling for `f` and `S` |
| --- | --- | --- |
| `mixed.policy` | `stay_not_honoured`, pins `legacy::unwrap(Opaque *)` | `no_session` |
| `retained.policy` | The macro's root stays intact | `Ok("acme::detail")` |

The second policy reproduces the first policy's adopted block pin
without adopting the unrelated lookup pins. Each native Map replay
matched its recorded inputs, edits and pins. The baseline planner
still refuses the lookup in both runs. The probe checks the exact
session separately and leaves the planner's output unchanged.

`post.cpp` manually applies the two checked spellings and the moved
opening. Both Clang 19 and GCC compile it and the original source.
The unrelated macro in `memory.h` and the line-dependent paste retain
their original values.
