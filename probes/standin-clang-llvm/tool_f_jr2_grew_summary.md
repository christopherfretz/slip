# Tool F jr=2: Why 13 `found_set_grew_only` Keys (291 Rows) Were Still Refused

Binary: `771a211598cf` (`f68faad24d40` + cherry-pick of `wip/tool-f` `f958ad858b40`).
Judgment: `jr=2` (`vr=9223372036854775809`), `clang -> llvm` on `BasicTests`, policy `moves clang::PreprocessedEntity`.

## Root cause

**All 13 of the 13 remaining `found_set_grew_only` keys (291 rows) are dependent range-based `for` loops (`CXXForRangeStmt`) inside read-only `llvm/ADT` and `llvm/Support` templates.**

In `crates/slip_digest/src/stmt.rs` (`range_for`), `OperLookups::by_stmt` (definition-context ordinary operator candidates `!=`, `==`, `++`, `*` of a dependent range-for) is written directly with `w.write_refs_sorted(s, &decls)` without going through the relaxed set-site mechanism (`RelaxedSite` / `SetJoin`). Because those candidates stay strict inside the relaxed digest stream, `pre_u.relaxed != post_u.relaxed` at `crates/slip_verify/src/compare.rs:1277` (`verify.relaxed.refused` increments; in `FileEntryTest.cpp`, `verify.relaxed.accepted = 95`, `verify.relaxed.refused = 7`, `verify.findings.changed = 8` where the 8th is `PointerIntPairInfo` `declarations` rollup).

- **Scope class of gained candidates:** Because `range_for` bypasses `RelaxedSite`, no `RelaxedSite` / `scoped` field is emitted for the range-for `OperLookups::by_stmt` site at all (the 10–14 gained candidates are moved `clang::operator==` / `clang::operator!=` overloads on `clang::CustomizableOptional` and `clang::FileEntryRef`, which at written operator sites in the same unit would be `SCOPED_STAYER` and accepted by Tool F).
- **Parsed readers:** Every single one of the 325 `Changed` rows across all 15 keys in `jr=2` was reported by a reader that **parsed cleanly** (0 diagnostics in `jr=2`).

## Top 3 `found_set_grew_only` keys (full diffs in `tool_f_jr2_grew_top3_diffs.txt`)

1. **`6c8e9c99ebaa` — `src/llvm/include/llvm/ADT/DenseMap.h:731`** (`32` rows, `32/32` parsed readers; sample `FileEntryTest.cpp`):
   - Enclosing entity: **primary function template** `template <...> bool llvm::operator==(const DenseMapBase<...> &, const DenseMapBase<...> &)`.
   - Unrelaxed diff at `pre[342]` (`byte 1436`, `declarations`, `count: 2 -> 9`): `for (auto &KV : LHS)` at line 734 (`OperLookups::by_stmt`, right before `CompoundStmt`). The other 3 diffing sites (`DeclRefExpr` at `pre[255]`, `pre[493]`, `pre[553]`) are written `!=`/`==` operators whose `RelaxedSite` growth Tool F accepts.
2. **`143639ee246c` — `src/llvm/include/llvm/ADT/StringMap.h:285`** (`31` rows, `31/31` parsed readers; sample `FileEntryTest.cpp`):
   - Enclosing entity: **member function of class template** `bool llvm::StringMap<ValueTy, AllocatorTy>::operator==(const StringMap &) const`.
   - Unrelaxed diff at `pre[239]` (`byte 1050`, `declarations`, `count: 1 -> 6`): `for (const auto &KeyValue : *this)` at line 288 (`OperLookups::by_stmt`, right before `CompoundStmt`).
3. **`5c951e1cb301` — `src/llvm/include/llvm/ADT/STLExtras.h:1894`** (`31` rows, `31/31` parsed readers; sample `FileEntryTest.cpp`):
   - Enclosing entity: **primary function template** `template <typename T, typename E> constexpr bool llvm::is_contained(std::initializer_list<T>, const E &)`.
   - Unrelaxed diff at `pre[188]` (`byte 603`, `declarations`, `count: 0 -> 5`): `for (const T &V : Set)` at line 1894 (`OperLookups::by_stmt`, right before `IfStmt`).

## All 13 `found_set_grew_only` keys (every one has a dependent range-for)

| Rows (all parsed) | Key | File:line | Range-for in body |
|---:|---|---|---|
| 32 | `6c8e9c99ebaa` | `src/llvm/include/llvm/ADT/DenseMap.h:731` | `for (auto &KV : LHS)` |
| 31 | `143639ee246c` | `src/llvm/include/llvm/ADT/StringMap.h:285` | `for (const auto &KeyValue : *this)` |
| 31 | `5c951e1cb301` | `src/llvm/include/llvm/ADT/STLExtras.h:1894` | `for (const T &V : Set)` |
| 31 | `7e7481a8f00c` | `src/llvm/include/llvm/ADT/STLExtras.h:1780` | `for (auto &&A : Range)` |
| 31 | `8411e555a58a` | `src/llvm/include/llvm/ADT/STLExtras.h:1087` | `for (auto &GetHelperFn : GetHelperFns)` |
| 31 | `9c53618ecfc2` | `src/llvm/include/llvm/ADT/STLExtras.h:1058` | `for (auto &IncrementHelperFn : IncrementHelperFns)` |
| 31 | `e48bea03833c` | `src/llvm/include/llvm/ADT/STLExtras.h:1805` | `for (auto *A : Range)` |
| 24 | `4d839e253c8d` | `src/llvm/include/llvm/ADT/PagedVector.h:152` | `for (T *Page : PageToDataPtrs)` |
| 14 | `2467ed2a7b0b` | `src/llvm/include/llvm/Support/HashBuilder.h:177` | `for (auto &V : Value)` |
| 14 | `6e85e21f13d3` | `src/llvm/include/llvm/ADT/SetVector.h:359` | `for (const auto &entry : vector_)` |
| 10 | `daac5bf77ffd` | `src/llvm/include/llvm/ADT/StringSet.h:33` | `for (auto &&Str : C)` |
| 10 | `ec13ddff12e8` | `src/llvm/include/llvm/ADT/SmallPtrSet.h:455` | `for (const auto *KV : LHS)` |
| 1 | `8166622ec14e` | `src/llvm/include/llvm/ADT/MapVector.h:196` | `for (auto &I : Map)` |

## The other 2 `Changed` keys (34 rows, `enclosing_decls_rollup`)

- `9e671e61197f` — `src/llvm/include/llvm/ADT/PointerIntPair.h:167` (`32` rows, primary class template `PointerIntPairInfo`): `declarations` raw member-digest list changed (`2/7` hashes).
- `11add06555df` — `src/clang/include/clang/Basic/AllDiagnostics.h:31` (`2` rows, primary class template `StringSizerHelper`): `declarations` raw decl-digest list changed (`1/2` hashes, `static_assert`).
