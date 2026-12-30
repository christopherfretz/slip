# Incomplete pointees in Clang 19.1.7

**12 of 16 refused units define the pointee later. Four never do.**
All four use the same default argument in `Interpreter.h:115`.
Deferring every pending `default_delete<T>` instantiation to end of
unit would still encounter an incomplete type in these four. The
reduction below needs no call, object or function body.

## Unit evidence

Every row reproduced the diagnostic at `bits/unique_ptr.h:97:16`
in a single-unit `slip parse`. GCC is the exit result of
`g++-13 -fsyntax-only` on that unit. **Later** means a class
definition follows the indicated use in the same preprocessed unit.
The two numbers give physical lines of `g++-13 -E` output, including
line markers, for the use and the start of the definition. EOF means
no definition anywhere in that output. For the vector rows the first
number marks the inline constructor, and for the parent map it marks
the defaulted destructor.

| Unit | Pointee | Use | Later | Definition | Preprocessed order | GCC accepts |
|---|---|---|:---:|---|---:|:---:|
| `clang/lib/Interpreter/CodeCompletion.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | n | — | 345305 → EOF | yes |
| `clang/lib/Interpreter/IncrementalParser.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | n | — | 368391 → EOF | yes |
| `clang/lib/Interpreter/Interpreter.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | y | LLJIT.h:510 | 412012 → 424904 | yes |
| `clang/lib/Interpreter/Value.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | n | — | 259037 → EOF | yes |
| `clang/tools/clang-repl/ClangRepl.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | y | LLJIT.h:510 | 320530 → 401808 | yes |
| `clang/unittests/Interpreter/ExceptionTests/InterpreterExceptionTest.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | y | LLJIT.h:510 | 259067 → 367942 | yes |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | `llvm::orc::LLJITBuilder` | Interpreter.h:115 default argument = nullptr | n | — | 320405 → EOF | yes |
| `clang/tools/libclang/CIndex.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63895 → 63922 | yes |
| `clang/tools/libclang/CIndexCodeCompletion.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63895 → 63922 | yes |
| `clang/tools/libclang/CIndexDiagnostic.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63895 → 63922 | yes |
| `clang/tools/libclang/CXIndexDataConsumer.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 208132 → 208159 | yes |
| `clang/tools/libclang/CXLoadedDiagnostic.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63897 → 63924 | yes |
| `clang/tools/libclang/CXSourceLocation.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 175276 → 175303 | yes |
| `clang/tools/libclang/CXStoredDiagnostic.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63895 → 63922 | yes |
| `clang/tools/libclang/Indexing.cpp` | `clang::CXDiagnosticImpl` | CIndexDiagnostic.h:28 vector of unique_ptr, :31–32 inline constructor | y | CIndexDiagnostic.h:54 | 63895 → 63922 | yes |
| `clang/lib/AST/ParentMapContext.cpp` | `clang::ParentMapContext::ParentMap` | ParentMapContext.cpp:22 constructor, :24 defaulted destructor, :26 reset | y | ParentMapContext.cpp:59 | 295548 → 295583 | yes |

## Reading the uses

- `clang/include/clang/Interpreter/Interpreter.h:33` forward declares
  the builder. Lines 114–115 declare the constructor with a by-value
  `std::unique_ptr<llvm::orc::LLJITBuilder> JITBuilder = nullptr`.
  The class also has a pointer member at line 186 and declares its
  destructor out of line at 132. The definition, where included, is
  in `llvm/include/llvm/ExecutionEngine/Orc/LLJIT.h:510–512`.
  In each of the four EOF cases the only three occurrences of
  `LLJITBuilder` are the forward declaration, parameter and member.
  The dependency lists also omit `LLJIT.h`.
- `clang/tools/libclang/CIndexDiagnostic.h:25` forward declares the
  diagnostic. The inline constructor of `CXDiagnosticSetImpl` at
  lines 31–32 implicitly constructs the vector at line 28. Its
  destructor is declared at 34. The pointee definition begins at
  line 54 of the same header.
- `clang/include/clang/AST/ParentMapContext.h:67,72` declares the
  nested type and its owning pointer. In the original
  `clang/lib/AST/ParentMapContext.cpp`, the constructor, defaulted
  destructor and `Parents.reset()` occur at preprocessed lines
  295546, 295548 and 295550. The nested class definition follows at
  295583. The diagnostic alone does not distinguish which of those
  operations first requested deletion.

## Reduction for the four EOF cases

```cpp
#include <memory>
class Builder;
void declare_only(std::unique_ptr<Builder> b = nullptr);
```

`g++-13 -std=gnu++23 -fsyntax-only never.cpp` exits 0.
Single-unit `slip parse` exits 1 with one diagnosed shard:

```text
bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'Builder'
```

Removing only ` = nullptr` makes both tools accept the declaration.
The type remains incomplete. The difference is whether the declaration
has a default argument. There is no call using that default in either case.

## Checks and scope

The [wide run](https://github.com/christopherfretz/slip/blob/2f0b6cd1095d6f68fcb008d06470913681146c3a/wide/full/REPORT.md) identified the directories
and types. This check used the original LLVM and Clang 19.1.7 sources
on AArch64, GCC 13.3.0, libstdc++ 13 and `-std=gnu++23`. The read-only
compilation database supplied each unit's working directory, include
paths, macros and flags. I changed the dialect from C++17, added the GCC
13 installation selector for Slip only and removed the object output
and compile-only switches for GCC preprocessing and syntax checks.
The parser was the local [turn 3](../turn-3/REPORT.md) tool
`97592faf4dd4770f1376b76501fbe1a0dba4e119` (unreviewed merges
620, 618, 619 and 616), Kiln `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.

I checked dependencies in the reported directories and matched
diagnostics by type. Four other Interpreter tests included the full
builder definition **before** the default argument and parsed cleanly:
`CodeCompletionTest.cpp`, `IncrementalProcessingTest.cpp`,
`InterpreterExtensionsTest.cpp` and `InterpreterTest.cpp`.
`CXExtractAPI.cpp` included the parent map header and parsed cleanly.
The two unrelated fuzzer failures in the wide report are outside this count.

## Unused default arguments

**Unreviewed Kiln `c1ba51a6f2f1cd4d31bd8f95e3d06eb4722ec15e`.** I rebuilt the same
Slip release source in a detached checkout with only the Kiln revision
changed locally. Each single-unit `slip parse` used the same database
entry as its baseline, a fresh store and a 3G memory budget. The
baseline here is Kiln `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.

**All seven LLJITBuilder units now parse.** This includes all four
units with no definition and three of the twelve with a later definition.
All seven share the default argument at `Interpreter.h:115`. The eight
`CXDiagnosticImpl` refusals and the one `ParentMap` refusal remain.
An unchanged
diagnostic means the entire standard error stream matched byte for
byte, including the type and source location.

| Unit | Definition later | Parses | Diagnostic vs baseline |
|---|:---:|:---:|---|
| `clang/lib/Interpreter/CodeCompletion.cpp` | n | y | cleared |
| `clang/lib/Interpreter/IncrementalParser.cpp` | n | y | cleared |
| `clang/lib/Interpreter/Value.cpp` | n | y | cleared |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | n | y | cleared |
| `clang/lib/Interpreter/Interpreter.cpp` | y | y | cleared |
| `clang/tools/clang-repl/ClangRepl.cpp` | y | y | cleared |
| `clang/unittests/Interpreter/ExceptionTests/InterpreterExceptionTest.cpp` | y | y | cleared |
| `clang/tools/libclang/CIndex.cpp` | y | n | unchanged |
| `clang/tools/libclang/CIndexCodeCompletion.cpp` | y | n | unchanged |
| `clang/tools/libclang/CIndexDiagnostic.cpp` | y | n | unchanged |
| `clang/tools/libclang/CXIndexDataConsumer.cpp` | y | n | unchanged |
| `clang/tools/libclang/CXLoadedDiagnostic.cpp` | y | n | unchanged |
| `clang/tools/libclang/CXSourceLocation.cpp` | y | n | unchanged |
| `clang/tools/libclang/CXStoredDiagnostic.cpp` | y | n | unchanged |
| `clang/tools/libclang/Indexing.cpp` | y | n | unchanged |
| `clang/lib/AST/ParentMapContext.cpp` | y | n | unchanged |

### Previously accepted controls

| Unit | Baseline exit | Baseline diagnostics | New exit | New diagnostics |
|---|---:|---:|---:|---:|
| `clang/lib/AST/ASTContext.cpp` | 0 | 0 | 0 | 0 |
| `clang/lib/Basic/SourceManager.cpp` | 0 | 0 | 0 | 0 |
| `clang/lib/Basic/Diagnostic.cpp` | 0 | 0 | 0 | 0 |

All three controls again produced one successful shard, no exclusions
and empty standard error. The observer, selection, shard and job counts
matched. Only the plan identifiers, timing, peak RSS and run paths
differed in the parse summaries. This comparison covers parsing only.
