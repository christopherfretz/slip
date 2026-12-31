# Log of the renames over all of clang

Tool `6939326278fe`, front end `f207dc27abc4`, built from that commit without an error. One line for each
patch of `patches/`, in the order in which they apply. "Hand edit" and "by `slip rename`" are counted apart.

- Front-end check, before any edit: of the 6 units that the front end of the pass over all of clang refused, **4 parse now** (`lib/Interpreter/CodeCompletion.cpp`, `IncrementalParser.cpp`, `Value.cpp`, `unittests/Interpreter/IncrementalCompilerBuilderTest.cpp`). `tools/clang-fuzzer/ClangFuzzer.cpp` and `ClangObjectiveCFuzzer.cpp` still miss `uint8_t` (21:39).
- `00-handle_cxx-cstdint`: **hand edit of the stand-in**. `tools/clang-fuzzer/handle-cxx/handle_cxx.h`, the one header that both units include, gets `#include <cstdint>`. 1 line, 1 file.
- `01-CallingConv`: **hand edit: Slip gap** (rename of an enumeration). `clang::CallingConv` is `CallingConv_clang`: 134 places in 56 files, by `rename-enums.py`. 10 of the places are in 4 generated files and 1 in the TableGen file they come from; the stand-in's `clang-tblgen` writes the same 4 files again byte for byte.
- `02-SyncScope`: **hand edit: Slip gap** (rename of an enumeration). `clang::SyncScope` is `SyncScope_clang`: 52 places in 4 files, by the same script.
- `03-format`: by `slip rename`, **tool defect sidestepped: 42 readers** (Slip's own proposal applied; of the 76 readers it touches 0 do not parse). exit 1, state `not_verified`; 128 places in 89 files; wall 1814 s, CPU 67655 s (map 363.3, verify 1444.1); peak of the top process 40 MiB, of a worker 2925, of all 37255; readers: unchanged 1166, by keys 0, decided {'fresh_name': 34}, NOT accepted 42; written unjudged 0, left 24.
- `04-TargetOptions`: by `slip rename`, **tool defect sidestepped: 22 readers** (Slip's own proposal applied; of the 567 readers it touches 0 do not parse). exit 1, state `not_verified`; 217 places in 69 files; wall 2144 s, CPU 76806 s (map 372.5, verify 1765.0); peak of the top process 39 MiB, of a worker 3220, of all 41536; readers: unchanged 675, by keys 0, decided {'fresh_name': 545}, NOT accepted 22; written unjudged 0, left 2.
