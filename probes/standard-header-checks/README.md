# Standard headers whose concept checks are left undecided

Six files, each one standard header and one struct to move. Nothing in them uses the header.
`slip` (main 9c3ac6a4d2) moves none of the six at C++20 and at C++23 with the level of a GCC 13 command (22): the engine ends with `rejected`,
because `slip verify` of the plain rename does not decide some checks inside the header. Each of these rows is the same before and after the move.
The files were run with libstdc++ 13.

    SLIP=/path/to/slip GCC=/usr/lib/gcc/x86_64-linux-gnu/13 bash run.sh <output directory> gnu++23 g++-13

The command in the database is `g++-13 -std=gnu++23 --gcc-install-dir=$GCC -c m.cpp`. The option is for the front end only (g++ does not know it). Without it
the front end takes the newest installed libstdc++. The whole output is in `rows/gnu++23.txt` and `rows/gnu++20.txt`.

| header | not decided | kind | keys | what it is |
|---|---|---|---|---|
| `memory`, `iterator`, `iostream` | `substitution/row-unresolved` | satisfaction | 1 | `<compare>`: `__3way_builtin_ptr_cmp`, where `operator<=>(t, u)` finds nothing for two pointers |
| `vector`, `functional` | `substitution/row-unresolved` | satisfaction | 14 | `iterator_concepts.h`: `__adl_imove<_Bit_iterator&>` and similar, where `iter_move(t)` finds nothing that fits; `__has_member_element_type<_Bit_const_iterator>` |
| `algorithm` | `spelling/decltype` | alias | 1 | `ranges_util.h`: the alias template `borrowed_subrange_t`, used under two parameter names |

`run.sh` prints, for each row that is not waived, its key, name, file and line, and whether the two images agree.
`row-unresolved` is a name that a failed requirement looked up without a result. The check itself has a definite answer (not satisfied).
Smaller forms: `three-way.cpp` (it still includes `<compare>`) and `alias-names.cpp`. In the second, equal parameter names (`B` for `C` in the last line)
make the row go away. `run.sh` takes their names too.

## A fact beside it

`unique-ptr-default-argument.cpp`, libstdc++ 13, `-std=gnu++23`: g++ 13 and 14 accept it. Clang 19 and 22 reject it, and so does the front end, which models Clang:
`sizeof` of the incomplete `D` in the destructor of `unique_ptr`, which `constexpr` makes them instantiate at the default argument. No request, no expectation.
