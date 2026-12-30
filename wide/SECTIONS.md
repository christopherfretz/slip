# Sections of the wide stand-in

A section run is closed world over ITS database: it is a DISCOVERY run (parse failures, plan gaps, refused readers), never a proof that the tree builds.

11 sections, 3945 units, each in exactly one. "Owned files" counts the C and C++ files below the owned paths,
read by a unit or not.

| Section | From | To | Destination | Units | Owned paths | Owned files |
|---|---|---|---|---|---|---|
| `clang-ast-sema` | `clang` | `llvm` | full | 309 | 32 | 717 |
| `clang-analysis` | `clang` | `llvm` | full | 305 | 26 | 469 |
| `clang-codegen-driver` | `clang` | `llvm` | full | 311 | 67 | 535 |
| `clang-tooling` | `clang` | `llvm` | full | 318 | 64 | 532 |
| `llvm-support` | `llvm` | `mason` | empty | 459 | 98 | 902 |
| `llvm-ir-analysis` | `llvm` | `mason` | empty | 384 | 92 | 780 |
| `llvm-transforms` | `llvm` | `mason` | empty | 418 | 40 | 772 |
| `llvm-codegen` | `llvm` | `mason` | empty | 372 | 33 | 670 |
| `llvm-target-mc` | `llvm` | `mason` | empty | 360 | 29 | 2225 |
| `llvm-debuginfo` | `llvm` | `mason` | empty | 318 | 42 | 678 |
| `llvm-object-jit` | `llvm` | `mason` | empty | 391 | 78 | 747 |

Under 300 units: none. Over 600: none.
