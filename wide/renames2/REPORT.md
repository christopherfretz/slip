ten more renames, tool 5d0b506873f3 (front end f020a069d3dd), 64 CPUs: one run for ten y (runs 3); state refused (two names alone: not_verified); names renamed by slip rename 0 of 10; readers not accepted 868 (finding kinds: none of the run for ten, which ends before the judge; of StringLiteral alone not_parsed 827, mismatch 41; of ConstantExpr alone 830, all not_parsed); places left 43; hand edits 204 (paste 82, list 0, forward declaration 0, other 122); names finished 10 of 10 (open: none); units that parse before -> after 1242 -> 1242 of 1,242; wall 8.5 min, all processes peak 32.26 GiB; tree after all patches aec9457238d3c38eafdb4c214726fc7741f71931

# Ten more renames over all of clang

**Slip alone: none of the ten. Slip's map plus 204 hand edits: all ten, and every unit that parsed before parses after.** The ten classes are `clang::StringLiteral`,
`Type`, `ArrayType`, `FunctionType`, `PointerType`, `VectorType`, `BinaryOperator`, `UnaryOperator`, `ConstantExpr` and `Value`; each is now called `<name>_clang`.

1. **One run for all ten is refused**, before any reader is judged. Nine of the ten names have a place that Slip has no step for.
2. **The one name that is not refused, `StringLiteral`, is not accepted either.** Slip edits the entry of the node list, `STRINGLITERAL(StringLiteral, Expr)`; the
   macros make `StringLiteralClass` and `VisitStringLiteral` from the same argument, so 827 of the 868 readers do not parse.
3. **What Slip's map found is right.** All 6,285 places that it would edit outside the node lists are applied unchanged by a script (`apply-names.py`), with no correction by hand.
   For `StringLiteral` they are 459 of the 463 edits of Slip's own candidate patch; the other four are entries of node lists.
4. **What was missing is small and has two shapes**: a class name that a macro makes or passes on (82 edits), and a name in a macro's own body (79). The other 43 are in `assert`s
   that this build does not parse.

Every figure is from one run.

## How to apply

`apply-all2.sh REPO COMMIT DIR` applies the patches `00` to `07` of `../renames` and then `08` to `29` of `patches/` to the tree that `wide/make-wide.sh` makes, in a git
repository of it (`prepare.sh`), and prints the tree id of the first line. Done once in a new worktree: it gives that id.

| Patch | What |
|---|---|
| `08-node-names` | by hand: the macros of the node lists ask for a node's class by `CLANG_NODE_NAME(X)`, a new macro that gives `X` as long as no name is switched on |
| `NN-<Name>-by-map` | the places that Slip's map of run A would edit, without the entries of node lists |
| `NN-<Name>-by-hand` | the name's line in `NodeNames.h`, which switches it on, and its places in macro bodies |
| `29-assertions-by-hand` | old names in code that only a build with assertions compiles |

The tree was parsed after the last patch only, not between two patches.

## Run A: all ten names in one run

`rename.sh ROOT OUT SLIP @ten.renames - -`: all of clang owned, `--free-in llvm`, `--write --candidate-patch`, a new plan, a new store, no `-j`.
Tool `5d0b506873f3`, front end `f020a069d3dd`. All figures are of this one run; a parse of the whole stand-in ran on the same CPUs at the same time, so its wall time is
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

## Run B: `StringLiteral` alone

| | Run B | Two names in one run, first report |
|---|---:|---:|
| Exit, state | 1, `not_verified` | 1, `not_verified` |
| Places / files | 463 / 106 | 62 / 16 |
| Wall min | 19.0 | 27.5 |
| CPU min | 719 | 1336 |
| Map s | 545 | 368 |
| Verify s | 584 | 1272 |
| Top process GiB | 0.03 | 0.04 |
| All processes GiB | 24.69 | 51.01 |
| Readers unchanged | 374 | 379 |
| Accepted by the fresh-name rule / by outcome | 0 / 0 | 733 / 0 |
| NOT accepted | 868 | 130 |
| Written unjudged / left | 0 / 30 | 2 / 2 |

Other work ran on the same CPUs, so the wall times are not comparable. It is cheaper than the two names of the first report because a reader that does not parse ends early.

Not accepted: 827 readers do not parse, all with the same first error, `Expr.h:1963:33: use of undeclared identifier 'StringLiteralClass'`. 41 parse but differ: the enumerator
`clang::Stmt::StringLiteralClass` is gone and `StringLiteral_clangClass` is new. Their other listed findings are `derived_indeterminate` with equal hashes before and after.
One finding of each kind in full: [refused-StringLiteral.md](refused-StringLiteral.md). **Here the judge is right**: the proposal is wrong.
`examples/run.sh SLIP macros WORK BinaryOperator` shows the same with one unit.

## Run C: `ConstantExpr` alone, after one forward declaration

In run A `ConstantExpr` is refused as `divergent` only, at a `friend class ConstantExpr;` in `Stmt.h`. Here `class ConstantExpr;` was first added by hand to the forward declarations of `Stmt.h`
(this line is not in the patches), then the name was run alone.

| | Run C |
|---|---:|
| Exit, state | 1, `not_verified` |
| Places / files | 125 / 55 |
| Wall min / CPU min | 17.0 / 620 |
| Map s / verify s | 643 / 370 |
| Top process GiB / all processes GiB | 0.04 / 23.94 |
| Readers unchanged | 396 |
| Accepted by the fresh-name rule / by outcome | 16 / 0 |
| NOT accepted | 830 |
| Written unjudged / left | 0 / 2 |

**One declaration removes the `divergent`; the node list then stops the name.** All 830 readers that are not accepted do not parse, with one first error:
`StmtNodes.inc:401:1: use of undeclared identifier 'ConstantExprClass'`. The 16 readers that do parse are accepted by the fresh-name rule.
Of the 125 edits, 123 are the places of the patches; the other two are the list entry `CONSTANTEXPR(ConstantExpr, FullExpr)` and `DEF_TRAVERSE_STMT(ConstantExpr, {})`.
The two places left are the same entry as an operand of another macro, and an `assert` in `Expr.cpp:340`.

## The hand edits

204 edits, each a line of [HAND.md](HAND.md), plus one new header of a few macros (`clang/Basic/NodeNames.h`), two `#include` lines, and one line in the header for each listed name.

| Kind | Edits |
|---|---:|
| paste changed (38 `X##Type`, 44 an argument used as the class and in a paste) | 82 |
| other: in a macro's body | 79 |
| other: in code that this build does not parse | 43 |
| list entry changed | 0 |
| forward declaration | 0 |
| specialization | 0 |

The three most frequent shapes:

```text
1. a name in a macro's body (79; 70 of them are Type)
   before  #define DEPENDENT_TYPE(Class, Base) case Type::Class:
   after   #define DEPENDENT_TYPE(Class, Base) case Type_clang::Class:

2. one argument is the class and a part of other names (44)
   before  bool WalkUpFrom##CLASS(CLASS *S) {
   after   bool WalkUpFrom##CLASS(CLANG_NODE_NAME(CLASS) *S) {

3. the class name is made by ## (38)
   before  #define TYPE(CLASS, BASE) bool Traverse##CLASS##Type(CLASS##Type *T);
   after   #define TYPE(CLASS, BASE) bool Traverse##CLASS##Type(CLANG_NODE_NAME(CLASS##Type) *T);
```

`CLANG_NODE_NAME(PointerType)` is `PointerType_clang` if `NodeNames.h` has the line `#define CLANG_NODE_IS_PointerType ~, PointerType_clang`, else `PointerType`. The lists and all pasted names
(`VisitPointerType`, `BinaryOperatorClass`, `PointerTypeLoc`, printed names) keep the old letters, so no generated file and no `Visit...` function changes.

### What Slip would need

- **Edit a name in a macro's body** when every expansion means the same class there. This is 79 of the edits. It would also settle the pastes of a name whose macros go through
  `CLANG_NODE_NAME`: with that macro in the tree first, each listed name has one refused place left, its line in `NodeNames.h` (shown on a small program:
  `examples/run.sh SLIP helper WORK BinaryOperator PointerType`).
- **Not edit an argument that the macro also pastes**, or refuse there. Today such an edit is accepted and breaks the image. The report of the run does not point at the entry.
- **`divergent`** for a `friend class X;` that is the first mention in some units: the same bytes from both kinds of reader.

## Units that parse

| Tree | Units with errors, of 1,242 |
|---|---:|
| after `00` to `07` | 0 |
| after `00` to `29` | 0 |

Both with `parse-units.sh`, the front end of this tool. A syntax check by GCC of the tree after `28` also has no error in any unit. That the ten names are free was tested by adding
`namespace clang { enum X {}; }` for each to five units (`free-names.py`): on the tree before, every name that the unit knows is an error, after it none. The places that
stood in code no unit parses are in [LEFT.md](LEFT.md).

## Not done, not measured

- No build and no test of the renamed tree.
- No run of Slip judged the final tree: that the edits mean the same is shown only by parsing. A run over the last tree with a declared rename was not tried.
- The other eight names were not run alone; run A shows a refused place for each.
- A build with assertions was checked by GCC for syntax only. Two files still fail there for `Module`, an older rename ([LEFT.md](LEFT.md)).
- Lines that became longer were not reformatted; the `\` at the end of macro lines are no longer in one column.
- Code for other systems (`#ifdef _WIN32`) was searched by text only, and the many parameters called `Type` in macro bodies were not read one by one. `clang/test` was not searched.
- The wall times of the runs include other work on the same machine.
