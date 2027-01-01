## Conflicts, each named

| Readers | Order | Class / kind | Text | Place | Entities |
|---|---|---|---|---|---|
| 1 | 1 | collision/binding / denotes_other | the name of clang::interp::APSInt is bound to llvm::APSInt | `src/clang/unittests/AST/Interp/toAPValue.cpp:69` | llvm::APSInt, clang::interp::APSInt, clang::operator<<, clang::ast_matchers::internal::matcher_hasAnyArgument0Matcher |
| 1 | 1 | collision/binding / denotes_other | the name of clang::interp::APSInt is bound to llvm::APSInt | `src/clang/unittests/AST/Interp/toAPValue.cpp:85` | llvm::APSInt, clang::interp::APSInt, clang::operator<<, clang::ast_matchers::internal::matcher_hasAnyArgument0Matcher |
| 1 | 1 | collision/binding / denotes_other | the name of clang::interp::APSInt is bound to llvm::APSInt | `src/clang/unittests/AST/Interp/toAPValue.cpp:141` | llvm::APSInt, clang::interp::APSInt, clang::operator<<, clang::ast_matchers::internal::matcher_hasAnyArgument0Matcher |
| 1 | 1 | collision/binding / denotes_other | the name of clang::interp::APSInt is bound to llvm::APSInt | `src/clang/unittests/AST/Interp/toAPValue.cpp:186` | llvm::APSInt, clang::interp::APSInt, clang::operator<<, clang::ast_matchers::internal::matcher_hasAnyArgument0Matcher |
| 0 | 1 | collision/declaration / ownership_merge | ownership_merge | `src/clang/include/clang/Analysis/CallGraph.h:42` | clang::CallGraph, llvm::CallGraph |

conflicts that name a renamed name: 0

## The four openings

- `AST/ASTFwd.h:17`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `AST/Type.h:111`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `UncheckedOptionalAccessModel.cpp:38`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `FlowSensitive/SolverTest.h:17`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- other openings not written: 0

## `place_read_two_ways`

0 items, by file: {}

## Readers refused, the image parses

distinct readers: 336

| Readers | Reason | One reader |
|---|---|---|
| 333 | finding: Changed | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 310 | finding: DerivedIndeterminate | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 286 | finding: Removed | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 286 | finding: Added | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 274 | finding: DerivedChanged | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 1 | binding: - | `None` |
| 1 | ownership_merge: merge | `None` |

## The 15 most frequent first errors

images not parsed 1, of them with a named first error 1, different texts 1

| Images | First error | Most frequent place (near, not exact) | One reader |
|---|---|---|---|
| 1 | reference to 'Value' is ambiguous | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:219` (1) | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp` |
