# WP-675 A use that finds another declaration of the same C-linkage entity

A read-only header declares one `extern "C"` entity in the root and in `acme`. The definition stays in the root. A use in `legacy` moves to `acme` and finds acme's declaration there. By the standard both declarations name one entity, and Clang keeps the value. GCC uses only what that declaration has.

`run.py` moves each program and builds it before and after. Results at C++20 and C++23, the same at both. Slip at main 3d68afcb99 (old loop and `--site-ladders`) and with the judged engine (06efae226d, `--judged-control`): **every program is published, in every mode, and verify has no finding.** The compile command names clang++ 19.

| Program | clang++ 19 | g++ 13, g++ 14, g++ 16.1 | |
|---|---|---|---|
| `default_template_argument` | 1 -> 1 | 1 -> 2 | wrong |
| `address_template_argument` | 2 -> 2 | 2 -> 1 | wrong |
| `constant_template_argument` | 7 -> 7 | 7 -> does not build | wrong |
| `const_variable` | 7 -> 7 | 7 -> does not build | wrong |
| `inline_function_called` | 7 -> 7 | 7 -> does not build | wrong |
| `plain_function_called` | 7 -> 7 | 7 -> 7 | right, must stay published if the price allows it |

Why verify sees nothing: the digest of a reference is the entity it names, not the declaration it was found through (`spec/digest-kinds.md`, `DeclRefExpr`).

What the front end records (`kiln++ -fsyntax-only -fkiln-dump-written-refs`, pin 93c1f65b63, C++20), the route of the use of `c` or `k`:

| Program | before | after |
|---|---|---|
| `address_template_argument`, `constant_template_argument`, `const_variable`, `inline_function_called`, `plain_function_called` | the root's two declarations (header and source file) | acme's declaration |
| `default_template_argument` | no route: dependent, `held def=1+adl` | the same row |

So the route tells the two images apart in five of the six programs. In the sixth the call is dependent, and its row is the same in both images.
