stay roots 80 (pins 77, friend 0, S2 3), followers 650 (S7 565, friend 85); the tie's other end is recorded y (its source line n); top root clang::IncrementalParser with 650 followers; images: from a stay 901, from a clash 135, other 127

# Which stays drag the rest

**One class drags all of them: `clang::IncrementalParser`.** All 650 followers hang on it, through friend lines. The 77 pins, `clang::Value` and `clang::ReplCodeCompleter` drag nobody.

**It stays only because its own `.cpp` file is one of the 6 units that the front end refused.** So its members have no definition in this run. The cause is one missing include that matters only in C++23 (part 4).

Two things differ from what one would expect:

- `PhysicalFriend` is not a rule by which an entity stays by itself. It is the name of a tie, as S7 is. Its 85 entities are followers, so the roots are 80 and not 165.
- "Every definition is inside this run" does not hold for the three S2 classes. All three are defined in refused units.

What is measured and how: the entities, rules and ties are from the last fold's `stay-explain.2` and the tie links in the store. **Nothing of the pass was run again.** The fold records for each follower the entity it is tied to, but only the first path it found, and not the source line. I looked up every source line here in the sources. Paths are below `clang/include/clang` unless they begin with `lib` or `unittests`.

**A check beyond the recorded paths.** I read all 2,821 tie links from the store and spread the stays over them again:

| Start from | Followers reached |
|---|---|
| all roots | 650, the same set as the fold's |
| `clang::IncrementalParser` alone | 650 |
| all roots but `clang::IncrementalParser` | **0** |

The first fold, which had no pins yet, has the same 3 + 650 entities. So by the ties, without this one root no other class would have followed. What the next fold would then pin or refuse is not known.

The 650 and `IncrementalParser` are one connected group. A stay of **any** member of it would drag all the others again.

## 1. The roots, and the friend rule

**S2, 3: a class of which a used or virtual member is declared but defined nowhere in the run.** `decl` is the file of the class, and all three definitions are in refused units.

| Class | Declared in | Members that hold it | Defined in (refused) | Followers |
|---|---|---|---|---|
| `clang::IncrementalParser` | `lib/Interpreter/IncrementalParser.h:40` | 6, e.g. `Parse(llvm::StringRef)`, `~IncrementalParser()` | `lib/Interpreter/IncrementalParser.cpp` | 650 |
| `clang::Value` | `Interpreter/Value.h` | 8, e.g. `Value(Interpreter *, void *)`, `clear()` | `lib/Interpreter/Value.cpp` | 0 |
| `clang::ReplCodeCompleter` | `Interpreter/CodeCompletion.h` | 1, `codeComplete(...)` | `lib/Interpreter/CodeCompletion.cpp` | 0 |

**S6, 77: a pin. The plan before could not write the place that opens the entity's namespace, so the next fold keeps the entity.** No pin has a tie to anything.

| Pins | Place | The plan's word | Examples |
|---|---|---|---|
| 74 | `AST/ASTFwd.h:17`, `namespace clang {` | `stay_not_honoured` | `clang::AddrLabelExpr`, `clang::AccessSpecDecl`, `clang::TypedefDecl` |
| 1 | `unittests/Analysis/FlowSensitive/SolverTest.h:17` | `stay_not_honoured` | `clang::dataflow::test::SolverTest` |
| 2 | `lib/Analysis/FlowSensitive/Models/UncheckedOptionalAccessModel.cpp:38` | `unkeyed_unit` | `clang::dataflow::UncheckedOptionalAccessModel`, `clang::dataflow::UncheckedOptionalAccessDiagnoser` |

By my reading the 74 also come from the one root. `ASTFwd.h` declares every node class with one macro over an `.inc` file (`#define STMT(DERIVED, BASE) class DERIVED;`). Some of these classes stay as followers, the others move, and one macro line cannot do both. So the plan refuses the opening and the next fold keeps the rest.

**PhysicalFriend, 85: a function that a class declares or defines in its own body as a friend stays with that class.** The tool's reason text is the rule `PhysicalFriend` with the arm `physical_friend`, then `via=1:<class>=<key>`; there is no further sentence. The comment in the tool's source says: "The entity and the class that physically writes its friend declaration stay together."

| Entity | Tied to | Source line |
|---|---|---|
| `clang::hash_value(APValue::LValuePathEntry)` | `clang::APValue` | `AST/APValue.h:236` `friend llvm::hash_code hash_value(LValuePathEntry A) {` |
| `clang::operator!=(ASTContext::import_iterator, ...)` | `clang::ASTContext` | `AST/ASTContext.h:951` `friend bool operator!=(import_iterator X, import_iterator Y) {` |
| `clang::operator\|(Parser::SkipUntilFlags, ...)` | `clang::Parser` | `Parse/Parser.h:1279` `friend constexpr SkipUntilFlags operator\|(SkipUntilFlags L,` |

## 2. The followers

**(a) The largest.** There is only one root with followers, so a list of 15 roots does not exist. These are the 15 entities below it with most followers on the recorded paths. The counts overlap: each line contains the lines that hang on it. Another order of the search would give other counts here, but not another root.

| Entity | Followers, with those of its followers | Directly | Hangs on |
|---|---|---|---|
| **`clang::IncrementalParser`** (root) | **650** | 2 | - |
| `clang::ASTContext` | 448 | 87 | `IncrementalParser` |
| `clang::Redeclarable` | 200 | 17 | `IncrementalParser` |
| `clang::OpenACCLoopConstruct` | 182 | 2 | `ASTContext` |
| `clang::ASTStmtReader` | 140 | 133 | `OpenACCLoopConstruct` |
| `clang::ASTDeclWriter` | 127 | 43 | `Redeclarable` |
| `clang::OMPDeclarativeDirective` | 80 | 2 | `ASTDeclWriter` |
| `clang::OMPChildren` | 78 | 1 | `OMPDeclarativeDirective` |
| `clang::OMPClauseReader` | 77 | 75 | `OMPChildren` |
| `clang::DeclContext` | 47 | 46 | `ASTContext` |
| `clang::ASTDeclReader` | 42 | 24 | `Redeclarable` |
| `clang::ASTStmtWriter` | 40 | 33 | `OpenACCLoopConstruct` |
| `clang::ASTReader` | 36 | 27 | `ASTContext` |
| `clang::CXXRecordDecl` | 33 | 3 | `ASTContext` |
| `clang::LambdaExpr` | 30 | 1 | `CXXRecordDecl` |
| `clang::Stmt` | 29 | 29 | `LambdaExpr` |

**(b) The chains.** All four start at `clang::IncrementalParser`, none at a namespace opening that was not written. Every tie in them is an unqualified `friend class X;`. Such a line declares `X` in the namespace of the class that writes it, so the two stay or move together, whichever stays first. The entities and their order are recorded; the lines are my reading.

`clang::SourceLocation`:

1. `IncrementalParser` stays (S2).
2. `ASTContext` follows: `AST/ASTContext.h:496` `friend class IncrementalParser;`
3. `ASTWriter` follows: `AST/ASTContext.h:493` `friend class ASTWriter;`
4. `SourceLocation` follows: `Basic/SourceLocation.h:90` `friend class ASTWriter;`

`clang::Type`:

1. `IncrementalParser` stays (S2).
2. `ASTContext` follows: `AST/ASTContext.h:496` `friend class IncrementalParser;`
3. `Type` follows: `AST/Type.h:2278` `friend class ASTContext;`

`clang::Expr`:

1. `IncrementalParser` stays (S2).
2. `ASTContext` follows: `AST/ASTContext.h:496` `friend class IncrementalParser;`
3. `OpenACCLoopConstruct` follows: `AST/StmtOpenACC.h:210` `friend class ASTContext;`
4. `ASTStmtReader` follows: `AST/StmtOpenACC.h:209` `friend class ASTStmtReader;`
5. `Expr` follows: `AST/Expr.h:139` `friend class ASTStmtReader;`

`clang::LabelStmt`:

1. `IncrementalParser` stays (S2).
2. `ASTContext` follows: `AST/ASTContext.h:496` `friend class IncrementalParser;`
3. `CXXRecordDecl` follows: `AST/ASTContext.h:495` `friend class CXXRecordDecl;`
4. `LambdaExpr` follows: `AST/DeclCXX.h:266` `friend class LambdaExpr;`
5. `Stmt` follows: `AST/Stmt.h:1120` `friend class LambdaExpr;`, in the nested class `LambdaExprBitfields`
6. `LabelStmt` follows: `AST/Stmt.h:159` `friend class LabelStmt;`, in the nested class `LabelStmtBitfields`

The other direct follower of the root is `Redeclarable`: `AST/Redeclarable.h:196` `friend class IncrementalParser;`. These two lines are the only ones in clang's headers that name the class as a friend.

## 3. The images that do not parse, by their first error

| First error | Images | Counted as |
|---|---|---|
| no operator for two `SourceLocation` (the class stays, its free operators move) | 899 | stay |
| undeclared `dyn_cast` at the end of `AST/Type.h` (its text stays, the alias in `Basic/LLVM.h` moves) | 2 | stay |
| **from a stay** | **901** | |
| redefinition of `TargetOptions` | 46 | clash |
| redefinition of `CallingConv` | 44 | clash |
| redefinition of `format` | 42 | clash |
| redefinition of `isASCII` | 3 | clash |
| **from a clash with a name of `llvm`** | **135** | |
| `expected namespace name` | 119 | other |
| undeclared `clang` | 6 | other |
| no `driver` or `tooling` in `clang` | 2 | other |
| **neither** | **127** | |

- All 901 follow from the one root, since `SourceLocation` and `Type` are both followers of it.
- No first error names `Module`, and none is at a macro place read two ways. The list has 147 items of the kind `place_read_two_ways`, but as gaps and not as the first error of an image.
- The 127 are all at a `using namespace clang...;` line whose namespace the image does not have. By my reading everything the unit saw of that namespace has moved, and the directive is left behind. That is a third cause, and a run with fewer stays may show it more often.
- These are first errors only. An image counted as "stay" can have a clash behind it: the report names `isASCII` with up to 517 readers, and here it is first in 3.

## 4. The 6 refused units

**A missing include refuses all 6. With that one header added on the command line (`-include`), the tool's front end parses all 6 without an error.** That was a separate `slip parse` of these units, with a store of its own; the sources were not changed.

`slip parse` prints and stores the first error without its notes. I repeated the 6 units with the survey's command lines: same errors as in the survey. The notes below are from `clang-19 -fsyntax-only` with the same flags, which reports the same error at the same place.

**Four units, one error:** `lib/Interpreter/IncrementalParser.cpp`, `lib/Interpreter/CodeCompletion.cpp`, `lib/Interpreter/Value.cpp`, `unittests/Interpreter/IncrementalCompilerBuilderTest.cpp`.

```
c++/13/bits/unique_ptr.h:97:16: error: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'
c++/13/bits/unique_ptr.h:404:4: note: in instantiation of member function 'std::default_delete<llvm::orc::LLJITBuilder>::operator()' requested here
clang/include/clang/Interpreter/Interpreter.h:115:69: note: in instantiation of member function 'std::unique_ptr<llvm::orc::LLJITBuilder>::~unique_ptr' requested here
clang/include/clang/Interpreter/Interpreter.h:33:7: note: forward declaration of 'llvm::orc::LLJITBuilder'
```

These notes are the same for the four. Only the way to `<memory>`, the header that brings in `unique_ptr.h`, differs:

| Unit | Included from |
|---|---|
| `IncrementalParser.cpp:13` | `IncrementalParser.h:16`, `AST/GlobalDecl.h:17`, `AST/Attr.h:17`, `AST/AttrIterator.h:16`, `Basic/LLVM.h:21`, `llvm/Support/Casting.h:20` |
| `CodeCompletion.cpp:14` | `AST/ASTImporter.h:17`, `AST/ASTImportError.h:17`, `llvm/Support/Error.h:17`, `llvm/ADT/Twine.h:12`, `llvm/ADT/SmallVector.h:29` |
| `Value.cpp:15` | `AST/ASTContext.h:18`, `AST/CanonicalType.h:17`, `AST/Type.h:21`, `AST/NestedNameSpecifier.h:18`, `Basic/Diagnostic.h:17`, `Basic/DiagnosticIDs.h:17`, `Basic/LLVM.h:21`, `llvm/Support/Casting.h:20` |
| `IncrementalCompilerBuilderTest.cpp:9` | `Basic/TargetOptions.h:17`, `Basic/OpenCLOptions.h:17`, `Basic/LangOptions.h:18`, `Basic/LLVM.h:21`, `llvm/Support/Casting.h:20` |

- **Where:** `LLJITBuilder` is incomplete at the default argument of the protected constructor of `clang::Interpreter`, `std::unique_ptr<llvm::orc::LLJITBuilder> JITBuilder = nullptr`. The temporary needs the destructor of the `unique_ptr`.
- **Why only here:** in C++23 that destructor is `constexpr`. `clang-19` accepts all four units with `-std=gnu++17` and `-std=gnu++20` and refuses them with `-std=gnu++23`, the standard of this stand-in. `g++-13` accepts them in C++23 too, so building the stand-in did not show it.
- **An include cures it:** `llvm/ExecutionEngine/Orc/LLJIT.h` before the class, for example in `Interpreter/Interpreter.h`. Tried with `-include`: all four parse. `lib/Interpreter/Interpreter.cpp` has that include already, which fits with its being accepted.
- **An out-of-line destructor does not, by my reading:** `~Interpreter()` is already defined out of line, and the error is at the default argument. An overload in place of the default argument should also help. I did not try that.

**Two units, another error:** `tools/clang-fuzzer/ClangFuzzer.cpp` and `tools/clang-fuzzer/ClangObjectiveCFuzzer.cpp`. No notes and no include stack:

```
clang/tools/clang-fuzzer/ClangFuzzer.cpp:21:39: error: unknown type name 'uint8_t'
clang/tools/clang-fuzzer/ClangObjectiveCFuzzer.cpp:21:39: error: unknown type name 'uint8_t'
```

- Not an incomplete type: the parameter `uint8_t *data` of `LLVMFuzzerTestOneInput` has no declaration, because nothing includes `<cstdint>`. `g++-13` refuses both units too.
- `#include <cstdint>` cures it (tried with `-include`: both parse). They hold no root.
