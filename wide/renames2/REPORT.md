# Ten more renames over all of clang: first version, after run A

Run A alone. The run of the names that are not refused, the hand edits and the parse of the result are still to come.

## Run A: all ten names in one run

`rename.sh ROOT OUT SLIP @ten.renames - -`: all of clang owned, `--free-in llvm`, `--write --candidate-patch`, a new plan, a new store, no `-j`.
Tool `5d0b50687`, front end `f020a069d`. All figures are of this one run; a parse of the whole stand-in ran on the same CPUs at the same time, so its wall time is
longer than it would be alone.

| | Run A, ten names | First report, two names in one run |
|---|---:|---:|
| Exit, state | 1, `refused` | 1, `not_verified` |
| Wall min | 8.5 | 27.5 |
| CPU min | 409 | 1336 |
| Map s | 441 | 368 |
| Verify s | not reached | 1272 |
| Top process GiB | 0.04 | 0.04 |
| All processes GiB | 32.26 | 51.01 |
| Places written | 0 | 62 |

The tool refused the edits after the map, before any reader was judged, and wrote neither the tree nor a candidate patch. In its words (without the 86
`refusal` lines: 83 `site_refused` places are in `refused-sites.tsv`, beside 8 places that some reader could not resolve; the 3 `divergent` ones are below):

```text
map: selected 1242, ok 1242, not ok 0, failed runs 0
state refused
edit 0 in 0 file(s); shared 0; most observers 0; nested 0
kept 19166; unresolved 0
refused site_refused 83
refused divergent 3
state refused
the edits were refused before any reader was judged: `accepted` below is of the edits of the rename alone
rename 2 clang::StringLiteral -> StringLiteral_clang: accepted in 868 readers, refused in 0
rename 3 clang::Type -> Type_clang: accepted in 0 readers, refused in 874: site_refused
rename 4 clang::ArrayType -> ArrayType_clang: accepted in 0 readers, refused in 873: site_refused
rename 5 clang::FunctionType -> FunctionType_clang: accepted in 0 readers, refused in 873: site_refused
rename 6 clang::PointerType -> PointerType_clang: accepted in 0 readers, refused in 873: site_refused
rename 7 clang::VectorType -> VectorType_clang: accepted in 0 readers, refused in 873: site_refused
rename 8 clang::BinaryOperator -> BinaryOperator_clang: accepted in 0 readers, refused in 846: divergent, site_refused
rename 9 clang::UnaryOperator -> UnaryOperator_clang: accepted in 0 readers, refused in 846: divergent, site_refused
rename 10 clang::ConstantExpr -> ConstantExpr_clang: accepted in 0 readers, refused in 846: divergent
rename 11 clang::Value -> Value_clang: accepted in 0 readers, refused in 11: site_refused
```

| Name | Places it would replace / files | of them, in an argument of a macro | Refused: in a macro body | Refused: made by `##` | Not resolved | What the run says of the name |
|---|---:|---:|---:|---:|---:|---|
| `clang::StringLiteral` | 463 / 106 | 7 | 0 | 0 | 0 | accepted in 868 readers, refused in 0 |
| `clang::Type` | 2327 / 164 | 60 | 70 | 0 | 5 | accepted in 0 readers, refused in 874: site_refused |
| `clang::ArrayType` | 249 / 80 | 7 | 0 | 1 | 0 | accepted in 0 readers, refused in 873: site_refused |
| `clang::FunctionType` | 508 / 92 | 5 | 0 | 1 | 0 | accepted in 0 readers, refused in 873: site_refused |
| `clang::PointerType` | 646 / 105 | 8 | 0 | 1 | 0 | accepted in 0 readers, refused in 873: site_refused |
| `clang::VectorType` | 351 / 72 | 3 | 0 | 1 | 0 | accepted in 0 readers, refused in 873: site_refused |
| `clang::BinaryOperator` | 1025 / 168 | 49 | 5 | 0 | 0 | accepted in 0 readers, refused in 846: divergent, site_refused |
| `clang::UnaryOperator` | 584 / 122 | 25 | 2 | 0 | 0 | accepted in 0 readers, refused in 846: divergent, site_refused |
| `clang::ConstantExpr` | 124 / 55 | 2 | 0 | 0 | 0 | accepted in 0 readers, refused in 846: divergent |
| `clang::Value` | 78 / 5 | 9 | 2 | 0 | 3 | accepted in 0 readers, refused in 11: site_refused |

Three kinds of place stop it. One such place refuses its name, and one refused name refuses all ten.

- **`site_refused macro_body`**: the name is a token of a macro's own body, e.g. `case Type::Class:` in a `#define TYPE(Class, Base)`.
- **`site_refused pasted`**: the name is made by `##`: `TYPE(Pointer, Type)` in `TypeNodes.inc`, where the macros write `Class##Type`.
- **`divergent`**: `friend class ConstantExpr;` in `Stmt.h` (also `UnaryOperator`, `BinaryOperator`). `Stmt.h` does not declare these classes
  before. In a unit that has seen a declaration the edit is tied to that class; in a unit where the friend declaration is the first mention it is
  plain text. The bytes are the same, `X_clang`, but the rule of `spec/edits.md` counts them as two different edits. `examples/friend-first` shows it
  in three lines; with `class ConstantExpr;` above it, the same rename is `verified`.

`examples/run.sh SLIP friend-first WORK ConstantExpr` and `examples/run.sh SLIP macros WORK Type PointerType BinaryOperator Value` show all three
kinds without clang. No option passes such a place (`--allow-partial` is about units that are not selected). So a split into five and five would be
refused as well: of the ten, only `StringLiteral` has no such place. It gets a run of its own.
