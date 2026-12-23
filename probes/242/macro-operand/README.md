# `#include MACRO` in a group no unit of the run enters

`code/` is owned, `dep/` is read-only, `legacy` moves to `acme`. `dep/dep.cpp` is outside the run and is built with `-DDEP_USES_OWN=1`.
In the run the group in `dep/dep.h` is skipped. Its include has a macro operand (`#include DEP_OWN_HEADER`), so the file it names is not
recorded: the resolution of such an include is always `Unresolved`.

`dep/dep.cpp` declares `legacy::size(long)` beside the owned `legacy::size(int)`. After the move the owned overload is in `acme`, and the
call in `dep.cpp` takes the other one.

Values, clang++ 19 and g++ 14, C++17/20/23: 7 before, 44 after the move.

| Command line of the units in the run | ordinary | site ladders | judged engine |
|---|---|---|---|
| `-DDEP_USES_OWN=0` | published | not published (reader not accepted) | not published (rejected) |
| the macro is not set | published | published | published |

Ladders and engine at 04f35af914. Main (ed4c90c1aa) publishes all four of its cases.
