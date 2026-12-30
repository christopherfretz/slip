# Sections of the wide stand-in

A section run is closed world over ITS database: it is a DISCOVERY run (parse failures, plan gaps, refused readers), never a proof that the tree builds.

11 sections, 3945 units, each in exactly one. "Owned files" counts the C and C++ files below the owned paths,
read by a unit or not.

| Section | From | To | Destination | Units | Owned paths | Owned files |
|---|---|---|---|---|---|---|
| `clang-ast-sema` | `clang` | `llvm` | full | 309 | 32 | 791 |
| `clang-analysis` | `clang` | `llvm` | full | 305 | 26 | 471 |
| `clang-codegen-driver` | `clang` | `llvm` | full | 311 | 67 | 543 |
| `clang-tooling` | `clang` | `llvm` | full | 318 | 64 | 535 |
| `llvm-support` | `llvm` | `mason` | empty | 459 | 98 | 911 |
| `llvm-ir-analysis` | `llvm` | `mason` | empty | 384 | 92 | 802 |
| `llvm-transforms` | `llvm` | `mason` | empty | 418 | 40 | 776 |
| `llvm-codegen` | `llvm` | `mason` | empty | 372 | 33 | 671 |
| `llvm-target-mc` | `llvm` | `mason` | empty | 360 | 29 | 2262 |
| `llvm-debuginfo` | `llvm` | `mason` | empty | 318 | 42 | 685 |
| `llvm-object-jit` | `llvm` | `mason` | empty | 391 | 78 | 767 |

Under 300 units: none. Over 600: none.
