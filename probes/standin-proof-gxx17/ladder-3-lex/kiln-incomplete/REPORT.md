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

## Second revision and survey comparison

**Unreviewed Kiln `d6bdebb923da16ceed02ab1776ac9ede217225d3`.** I rebuilt the same
Slip release source in a detached checkout with only the Kiln revision
changed locally. Each single-unit `slip parse` used the same database
entry as its baseline, a fresh store and a 3G memory budget. The
baseline here is Kiln `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.

**16 of 16 parsed.** All seven builder cases stayed clear. The eight
diagnostic implementation cases and the parent map case now also
parse. All 16 exited 0 with one successful shard and empty standard
error. The preamble format changed from 417 to 418. No store or
preamble was reused across revisions.

| Unit | First revision parses | Second revision parses | Second diagnostics |
|---|:---:|:---:|---:|
| `clang/lib/Interpreter/CodeCompletion.cpp` | y | y | 0 |
| `clang/lib/Interpreter/IncrementalParser.cpp` | y | y | 0 |
| `clang/lib/Interpreter/Interpreter.cpp` | y | y | 0 |
| `clang/lib/Interpreter/Value.cpp` | y | y | 0 |
| `clang/tools/clang-repl/ClangRepl.cpp` | y | y | 0 |
| `clang/unittests/Interpreter/ExceptionTests/InterpreterExceptionTest.cpp` | y | y | 0 |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | y | y | 0 |
| `clang/tools/libclang/CIndex.cpp` | n | y | 0 |
| `clang/tools/libclang/CIndexCodeCompletion.cpp` | n | y | 0 |
| `clang/tools/libclang/CIndexDiagnostic.cpp` | n | y | 0 |
| `clang/tools/libclang/CXIndexDataConsumer.cpp` | n | y | 0 |
| `clang/tools/libclang/CXLoadedDiagnostic.cpp` | n | y | 0 |
| `clang/tools/libclang/CXSourceLocation.cpp` | n | y | 0 |
| `clang/tools/libclang/CXStoredDiagnostic.cpp` | n | y | 0 |
| `clang/tools/libclang/Indexing.cpp` | n | y | 0 |
| `clang/lib/AST/ParentMapContext.cpp` | n | y | 0 |

### Previously accepted controls

Each cell is the parse exit code followed by the number of diagnostics.
The first revision is `c1ba51a6f2f1cd4d31bd8f95e3d06eb4722ec15e`.

| Unit | Original | First revision | Second revision |
|---|---:|---:|---:|
| `clang/lib/AST/ASTContext.cpp` | 0 / 0 | 0 / 0 | 0 / 0 |
| `clang/lib/Basic/SourceManager.cpp` | 0 / 0 | 0 / 0 | 0 / 0 |
| `clang/lib/Basic/Diagnostic.cpp` | 0 / 0 | 0 / 0 | 0 / 0 |

### Round-zero survey on BasicTests and FormatTests

**163 units had byte-equal digest lines and 5 differed in declaration
sequence only.** All 3,478,040 entity rows matched byte for byte,
including 274,680 live rows. Both surveys completed all 168 units.
The first revision took 142.81 seconds and the second took 142.27
seconds with four slots each.

| Compared bytes | Units equal | Units different |
|---|---:|---:|
| Complete stream including configuration | 0 | 168 |
| Everything after the configuration header | 163 | 5 |
| Unit items | 168 | 0 |
| Initialization order | 168 | 0 |
| Declaration sequence | 163 | 5 |
| Order effects, including unknown states | 168 | 0 |
| Keyed and unkeyed entity rows | 168 | 0 |

The comparison uses the immediately preceding revision
`c1ba51a6f2f1cd4d31bd8f95e3d06eb4722ec15e` and the second revision
`d6bdebb923da16ceed02ab1776ac9ede217225d3`, both unreviewed.
The input is the same 168-command rung-2 tree with 421 owned files,
GCC 13 and GNU C++23. Each `slip migrate survey` used its own new
store, output and temporary directory. Each ran only the round-zero
worker pool. No migration plan, image or judgment was requested.

A normal survey saves Slip's semantic digests. The separate Kiln
outcome comparison in a verification shard requires an image. To read
Kiln's outcome for the unchanged source, both survey binaries had the
same local observation added after the survey walk, while the unit
was still live. It called `Unit::outcome(OutcomeMap::Identity)`
without changing parse options. The single-unit checks above used
the unmodified Slip code.

The comparison pairs files by main source and checks the complete
line streams byte for byte. The lines contain the scheme, configuration,
unit status and digest, initialization order, sequence and effects,
then every keyed and unkeyed row in Kiln order, including non-live
rows. Each row carries its key or unkeyed index, kind, liveness and
either the four components (`core`, `position`, `name_text`,
`spelled_text`) or its state and any unknown reason. Local declaration
numbers and display names are reporting metadata outside those lines.

#### First differences

Line 1 differed identically in all 168 units. Kiln includes its build
ID in the configuration digest (`kiln_driver/src/outcome.rs:274`).
The scheme and the whole-unit unknown field stayed the same. Here and
below, minus is the first revision and plus is the second.

```diff
-scheme=kiln-outcome-1 config=4d8e83738778e51af147b64508a397c9 unknown=None
+scheme=kiln-outcome-1 config=fbb8448e4157f11752a6d2e7d300303c unknown=None
```

After that header, the first and only difference in each of these
five units was line 4, the `core` field of `order.sequence`. These
are unit-level digests, so there is no entity key on those lines.

`src/clang/lib/Basic/CodeGenOptions.cpp`

```diff
-sequence core=15b5a1dfa40be9f3b513a4c89d2bba7b position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
+sequence core=b64858d0e565016d269c78691e575cc0 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
```

`src/clang/lib/Format/FormatTokenLexer.cpp`

```diff
-sequence core=03cb13cb1ee828479d86b126439ecec6 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
+sequence core=056190c4c06b9e8fd0d8c0ad0e5c2ae8 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
```

`src/clang/lib/Format/MacroExpander.cpp`

```diff
-sequence core=cb3be6a74f7fd2761ee8b2b3a805f03c position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
+sequence core=ab137c7ad3f21aba7352fe78cef4287a position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
```

`src/clang/lib/Format/SortJavaScriptImports.cpp`

```diff
-sequence core=0ffac95b8692cd89cab50a5e1f49d12d position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
+sequence core=465e4420ef3e854ada7b9306ec57c8a7 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
```

`src/clang/lib/Format/UnwrappedLineParser.cpp`

```diff
-sequence core=07239dc0224e75827eebda7bc8700c60 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
+sequence core=ffe00109e2d8c45427b2c80737b41976 position=00000000000000000000000000000000 name_text=00000000000000000000000000000000 spelled_text=00000000000000000000000000000000
```

Both revisions gave the same unknown order-effects result for all
five. The reason was `early name` in `FormatTokenLexer.cpp` and
`UnwrappedLineParser.cpp`, and `use outside a function` in the other
three. The sequence changes therefore remain unresolved by the
effects model. This survey did not compare generated code.

## Final revision

**The equivalence fails.** There were **111 units with a definition at
the end but no change to `order.sequence`**. The reverse exception count
was **zero**. All five units whose sequence changed against the original
pin had at least one such definition. The other 52 had neither event.

For example, `FormatToken.cpp` and `UnwrappedLineParser.cpp` each had
exactly one queued body, defined at the end of the unit in both cases.
Both traces named `std::shared_ptr<clang::format_clang::TokenRole>::shared_ptr`
at `src/clang/lib/Format/FormatToken.h:299:3`. Only `UnwrappedLineParser.cpp`
changed sequence. The [per-unit trace](#per-unit-trace) lists the 111
counterexamples first.

The final unreviewed Kiln revision is `68fb505c34143edb477a5af31621955116597cc5`.
The base is Slip's original pin `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`,
four commits earlier. Slip source stayed at
`97592faf4dd4770f1376b76501fbe1a0dba4e119`. All runs used fresh stores
and the same GNU C++23 commands on AArch64.

### Single-unit parses

All 16 previously refused units and all three controls parsed cleanly.
The uninstrumented release binary produced one successful shard per
command. Every standard error stream was empty.

| Unit | Original group | Final exit | Final diagnostics |
|---|---|---:|---:|
| `clang/lib/AST/ParentMapContext.cpp` | Defined later | 0 | 0 |
| `clang/lib/Interpreter/CodeCompletion.cpp` | Never defined | 0 | 0 |
| `clang/lib/Interpreter/IncrementalParser.cpp` | Never defined | 0 | 0 |
| `clang/lib/Interpreter/Interpreter.cpp` | Defined later | 0 | 0 |
| `clang/lib/Interpreter/Value.cpp` | Never defined | 0 | 0 |
| `clang/tools/clang-repl/ClangRepl.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CIndex.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CIndexCodeCompletion.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CIndexDiagnostic.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CXIndexDataConsumer.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CXLoadedDiagnostic.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CXSourceLocation.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/CXStoredDiagnostic.cpp` | Defined later | 0 | 0 |
| `clang/tools/libclang/Indexing.cpp` | Defined later | 0 | 0 |
| `clang/unittests/Interpreter/ExceptionTests/InterpreterExceptionTest.cpp` | Defined later | 0 | 0 |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | Never defined | 0 | 0 |
| `clang/lib/AST/ASTContext.cpp` | Control | 0 | 0 |
| `clang/lib/Basic/Diagnostic.cpp` | Control | 0 | 0 |
| `clang/lib/Basic/SourceManager.cpp` | Control | 0 | 0 |

### Final release surveys

The two comparisons below use the original base `60cbf58e9be4`
and the previous proposal (P2) `d6bdebb923da` against the final head
`68fb505c3414`. Each column gives **equal / different** unit counts
out of 168. The base and final surveys ran from fresh stores on the
same rung-2 inputs. P2 is the saved survey above. The same local
capture took the identity outcome after each round-zero walk in all
three builds. The comparison used the full byte strings, paired by
main file, with the build-specific header counted separately.

| Component | Base to final | P2 to final |
|---|---:|---:|
| Configuration header | 0 / 168 | 0 / 168 |
| Everything after that header | 162 / 6 | 45 / 123 |
| Unit items | 168 / 0 | 168 / 0 |
| Initialization order | 168 / 0 | 168 / 0 |
| Declaration sequence | 163 / 5 | 154 / 14 |
| Order effects, including unknown states | 168 / 0 | 168 / 0 |
| Keyed and unkeyed entity rows | 167 / 1 | 53 / 115 |

**Declaration sequence changes against base**

- `src/clang/lib/Basic/CodeGenOptions.cpp`
- `src/clang/lib/Format/FormatTokenLexer.cpp`
- `src/clang/lib/Format/MacroExpander.cpp`
- `src/clang/lib/Format/SortJavaScriptImports.cpp`
- `src/clang/lib/Format/UnwrappedLineParser.cpp`

**Declaration sequence changes against P2**

- `src/clang/unittests/Format/BracesInserterTest.cpp`
- `src/clang/unittests/Format/BracesRemoverTest.cpp`
- `src/clang/unittests/Format/FormatTest.cpp`
- `src/clang/unittests/Format/FormatTestCSharp.cpp`
- `src/clang/unittests/Format/FormatTestComments.cpp`
- `src/clang/unittests/Format/FormatTestJava.cpp`
- `src/clang/unittests/Format/FormatTestMacroExpansion.cpp`
- `src/clang/unittests/Format/FormatTestObjC.cpp`
- `src/clang/unittests/Format/FormatTestTextProto.cpp`
- `src/clang/unittests/Format/FormatTestVerilog.cpp`
- `src/clang/unittests/Format/IntegerLiteralSeparatorTest.cpp`
- `src/clang/unittests/Format/ObjCPropertyAttributeOrderFixerTest.cpp`
- `src/clang/unittests/Format/QualifierFixerTest.cpp`
- `src/clang/unittests/Format/SortIncludesTest.cpp`

**Entity rows.** All 274,686 live rows matched the base byte for byte
in their original order. The sole row difference against the base was in
`src/clang/lib/Rewrite/HTMLRewrite.cpp`. Three non-live constructor rows
were absent in the final capture, leaving 3,480,603 rows in total.
The base recorded these three names and keys.

| Name | Key |
|---|---|
| `std::__shared_ptr<clang::html::RelexRewriteCache, __gnu_cxx::_S_atomic>::__shared_ptr()` | `2d76612d2d5995aa583eef8ad66698f6` |
| `std::shared_ptr<clang::html::RelexRewriteCache>::shared_ptr(std::nullptr_t)` | `9a51e3a45bf08cfa0037c44984c1551b` |
| `std::shared_ptr<clang::html::RelexRewriteCache>::shared_ptr()` | `f4a1136d414f7e9345cd126a52c6c283` |

Against P2 the final capture added 2,563 rows and preserved every P2 row
in order. Of the additions, 2,557 were non-live. The six live additions
were `std::_Optional_payload_base<long>::_M_engaged` in `FileManager.cpp`
and `std::_Optional_payload_base<clang::format_clang::FormatStyle>::_M_engaged`
in `BracesInserterTest.cpp`, `BracesRemoverTest.cpp`,
`FormatTestMacroExpansion.cpp`, `IntegerLiteralSeparatorTest.cpp` and
`ObjCPropertyAttributeOrderFixerTest.cpp`. All six also existed at base.

### Held constexpr bodies

The optimized assertion build ran the same round-zero survey at
`68fb505c3414` with `KILN_TRACE_HELD_CONSTEXPR=1`. Two local changes
passed the switch through Slip's worker environment filter and retained
standard error for successful workers. No assertion fired. All 168
captured outcomes, including their configuration headers, matched the
final release build byte for byte.

All 416 queued requests in 116 units had corresponding definitions
at the end of their unit. Each definition matched an earlier request
by declaration ID, qualified name and first reference in the same
worker log. The sequence comparison uses the original pin as its base.

#### Body and first reference

Each number identifies a name and first reference as printed by the
trace. Source paths are relative to the stand-in root. Library paths
use `libstdc++/13` for the system include directory. Different include
spellings of `FormatToken.h` are preserved.

| No. | Qualified name | First reference | Units | Of those, sequence changed |
|---:|---|---|---:|---:|
| 1 | `std::_Vector_base<std::function<void (llvm::PassBuilder &)>, std::allocator<std::function<void (llvm::PassBuilder &)>>>::_Vector_impl::_Vector_impl` | `libstdc++/13/bits/stl_vector.h:315:7` | 1 | 1 |
| 2 | `std::_Vector_base<std::function<void (llvm::PassBuilder &)>, std::allocator<std::function<void (llvm::PassBuilder &)>>>::~_Vector_base` | `libstdc++/13/bits/stl_vector.h:531:7` | 1 | 1 |
| 3 | `std::__uniq_ptr_impl<clang::DiagnosticConsumer, std::default_delete<clang::DiagnosticConsumer>>::__uniq_ptr_impl` | `libstdc++/13/bits/unique_ptr.h:242:7` | 83 | 3 |
| 4 | `std::allocator<std::function<void (llvm::PassBuilder &)>>::~allocator` | `libstdc++/13/bits/stl_vector.h:133:14` | 1 | 1 |
| 5 | `std::operator==<APFloat[], default_delete<llvm::APFloat[]>>` | `src/llvm/include/llvm/ADT/APFloat.h:734:45` | 43 | 0 |
| 6 | `std::operator==<DiagnosticConsumer, default_delete<clang::DiagnosticConsumer>>` | `src/clang/include/clang/Basic/Diagnostic.h:576:42` | 83 | 3 |
| 7 | `std::operator==<LineTableInfo, default_delete<clang::LineTableInfo>>` | `src/clang/include/clang/Basic/SourceManager.h:1596:48` | 66 | 3 |
| 8 | `std::shared_ptr<clang::format_clang::TokenRole>::shared_ptr` | `src/clang/include/../lib/Format/FormatToken.h:299:3` | 2 | 0 |
| 9 | `std::shared_ptr<clang::format_clang::TokenRole>::shared_ptr` | `src/clang/lib/Format/FormatToken.h:299:3` | 20 | 4 |
| 10 | `std::shared_ptr<clang::format_clang::TokenRole>::shared_ptr` | `src/clang/unittests/Format/../../lib/Format/FormatToken.h:299:3` | 4 | 0 |
| 11 | `std::shared_ptr<llvm::MemoryBuffer>::shared_ptr` | `src/llvm/include/llvm/Target/TargetOptions.h:137:5` | 36 | 1 |
| 12 | `std::shared_ptr<std::chrono::tzdb_list::_Node>::shared_ptr` | `libstdc++/13/chrono:2760:12` | 75 | 3 |
| 13 | `std::vector<std::function<void (llvm::PassBuilder &)>>::~vector` | `src/clang/lib/Basic/CodeGenOptions.cpp:14:17` | 1 | 1 |

#### Per-unit trace

The last column lists body numbers in `defined-at-end` log order.
A dash means the unit had no such definition.

##### Unchanged sequence with definitions at the end (111)

| Unit | Queued | Defined at end |
|---|---:|---|
| `src/clang/lib/Basic/Attributes.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Builtins.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/DarwinSDKInfo.cpp` | 1 | 12 |
| `src/clang/lib/Basic/Diagnostic.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/DiagnosticIDs.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/FileEntry.cpp` | 1 | 12 |
| `src/clang/lib/Basic/FileManager.cpp` | 1 | 12 |
| `src/clang/lib/Basic/FileSystemStatCache.cpp` | 1 | 12 |
| `src/clang/lib/Basic/IdentifierTable.cpp` | 2 | 6, 3 |
| `src/clang/lib/Basic/Module.cpp` | 2 | 12, 5 |
| `src/clang/lib/Basic/NoSanitizeList.cpp` | 4 | 12, 6, 3, 7 |
| `src/clang/lib/Basic/OpenCLOptions.cpp` | 4 | 6, 3, 11, 5 |
| `src/clang/lib/Basic/ProfileList.cpp` | 5 | 11, 12, 6, 3, 7 |
| `src/clang/lib/Basic/Sarif.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/SourceLocation.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/SourceManager.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/SourceMgrAdapter.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Basic/TargetInfo.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/AArch64.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/AMDGPU.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/ARC.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/ARM.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/AVR.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/BPF.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/CSKY.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/DirectX.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/Hexagon.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/Lanai.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/Le64.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/LoongArch.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/M68k.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/MSP430.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/Mips.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/NVPTX.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/OSTargets.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/PNaCl.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/PPC.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/RISCV.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/SPIR.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/Sparc.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/SystemZ.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/TCE.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/VE.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Targets/WebAssembly.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/X86.cpp` | 4 | 11, 5, 6, 3 |
| `src/clang/lib/Basic/Targets/XCore.cpp` | 2 | 11, 5 |
| `src/clang/lib/Basic/Warnings.cpp` | 2 | 6, 3 |
| `src/clang/lib/Basic/XRayLists.cpp` | 4 | 12, 6, 3, 7 |
| `src/clang/lib/Format/AffectedRangeManager.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/BreakableToken.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/ContinuationIndenter.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/DefinitionBlockSeparator.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/Format.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/FormatToken.cpp` | 1 | 9 |
| `src/clang/lib/Format/IntegerLiteralSeparatorFixer.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/MacroCallReconstructor.cpp` | 1 | 9 |
| `src/clang/lib/Format/NamespaceEndCommentsFixer.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/ObjCPropertyAttributeOrderFixer.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/QualifierAlignmentFixer.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/TokenAnalyzer.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/TokenAnnotator.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/UnwrappedLineFormatter.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/UsingDeclarationsSorter.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/WhitespaceManager.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Lex/DependencyDirectivesScanner.cpp` | 2 | 6, 3 |
| `src/clang/lib/Lex/HeaderMap.cpp` | 1 | 12 |
| `src/clang/lib/Lex/HeaderSearch.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/InitHeaderSearch.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/Lexer.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/lib/Lex/LiteralSupport.cpp` | 6 | 5, 11, 6, 3, 12, 7 |
| `src/clang/lib/Lex/MacroArgs.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/MacroInfo.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/ModuleMap.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/lib/Lex/PPCaching.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/PPCallbacks.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/PPConditionalDirectiveRecord.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/PPDirectives.cpp` | 5 | 12, 6, 3, 7, 5 |
| `src/clang/lib/Lex/PPExpressions.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/lib/Lex/PPLexerChange.cpp` | 4 | 12, 6, 3, 7 |
| `src/clang/lib/Lex/PPMacroExpansion.cpp` | 5 | 12, 5, 6, 3, 7 |
| `src/clang/lib/Lex/Pragma.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/lib/Lex/PreprocessingRecord.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/Preprocessor.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/lib/Lex/PreprocessorLexer.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/ScratchBuffer.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/TokenConcatenation.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Lex/TokenLexer.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Rewrite/HTMLRewrite.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Rewrite/Rewriter.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Rewrite/TokenRewriter.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Tooling/Core/Diagnostic.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Tooling/Core/Replacement.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Tooling/Inclusions/HeaderAnalysis.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/lib/Tooling/Inclusions/HeaderIncludes.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/unittests/Basic/DarwinSDKInfoTest.cpp` | 1 | 12 |
| `src/clang/unittests/Basic/DiagnosticTest.cpp` | 2 | 6, 3 |
| `src/clang/unittests/Basic/FileManagerTest.cpp` | 1 | 12 |
| `src/clang/unittests/Basic/LineOffsetMappingTest.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/unittests/Basic/SarifTest.cpp` | 4 | 12, 6, 3, 7 |
| `src/clang/unittests/Basic/SourceManagerTest.cpp` | 5 | 6, 3, 12, 7, 5 |
| `src/clang/unittests/Format/CleanupTest.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/unittests/Format/ConfigParseTest.cpp` | 1 | 12 |
| `src/clang/unittests/Format/FormatReplacementTest.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/unittests/Format/FormatTestRawStrings.cpp` | 4 | 6, 3, 12, 7 |
| `src/clang/unittests/Format/FormatTokenSourceTest.cpp` | 5 | 10, 6, 3, 12, 7 |
| `src/clang/unittests/Format/MacroCallReconstructorTest.cpp` | 5 | 10, 6, 3, 12, 7 |
| `src/clang/unittests/Format/MacroExpanderTest.cpp` | 5 | 10, 6, 3, 12, 7 |
| `src/clang/unittests/Format/ObjCPropertyAttributeOrderFixerTest.cpp` | 5 | 6, 3, 12, 7, 8 |
| `src/clang/unittests/Format/QualifierFixerTest.cpp` | 5 | 6, 3, 12, 7, 8 |
| `src/clang/unittests/Format/TokenAnnotatorTest.cpp` | 5 | 10, 6, 3, 12, 7 |

##### Changed sequence with definitions at the end (5)

| Unit | Queued | Defined at end |
|---|---:|---|
| `src/clang/lib/Basic/CodeGenOptions.cpp` | 5 | 11, 1, 4, 2, 13 |
| `src/clang/lib/Format/FormatTokenLexer.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/MacroExpander.cpp` | 5 | 9, 6, 3, 12, 7 |
| `src/clang/lib/Format/SortJavaScriptImports.cpp` | 5 | 6, 3, 12, 7, 9 |
| `src/clang/lib/Format/UnwrappedLineParser.cpp` | 1 | 9 |

##### Unchanged sequence with no definitions at the end (52)

| Unit | Queued | Defined at end |
|---|---:|---|
| `src/clang/lib/Basic/ASTSourceDescriptor.cpp` | 0 | — |
| `src/clang/lib/Basic/CLWarnings.cpp` | 0 | — |
| `src/clang/lib/Basic/CharInfo.cpp` | 0 | — |
| `src/clang/lib/Basic/Cuda.cpp` | 0 | — |
| `src/clang/lib/Basic/DiagnosticOptions.cpp` | 0 | — |
| `src/clang/lib/Basic/ExpressionTraits.cpp` | 0 | — |
| `src/clang/lib/Basic/LangOptions.cpp` | 0 | — |
| `src/clang/lib/Basic/LangStandards.cpp` | 0 | — |
| `src/clang/lib/Basic/MakeSupport.cpp` | 0 | — |
| `src/clang/lib/Basic/ObjCRuntime.cpp` | 0 | — |
| `src/clang/lib/Basic/OpenMPKinds.cpp` | 0 | — |
| `src/clang/lib/Basic/OperatorPrecedence.cpp` | 0 | — |
| `src/clang/lib/Basic/ParsedAttrInfo.cpp` | 0 | — |
| `src/clang/lib/Basic/SanitizerSpecialCaseList.cpp` | 0 | — |
| `src/clang/lib/Basic/Sanitizers.cpp` | 0 | — |
| `src/clang/lib/Basic/Stack.cpp` | 0 | — |
| `src/clang/lib/Basic/TargetID.cpp` | 0 | — |
| `src/clang/lib/Basic/TokenKinds.cpp` | 0 | — |
| `src/clang/lib/Basic/TypeTraits.cpp` | 0 | — |
| `src/clang/lib/Basic/Version.cpp` | 0 | — |
| `src/clang/lib/Basic/XRayInstr.cpp` | 0 | — |
| `src/clang/lib/Format/MatchFilePath.cpp` | 0 | — |
| `src/clang/lib/Rewrite/DeltaTree.cpp` | 0 | — |
| `src/clang/lib/Rewrite/RewriteRope.cpp` | 0 | — |
| `src/clang/lib/Support/RISCVVIntrinsicUtils.cpp` | 0 | — |
| `src/clang/lib/Tooling/Inclusions/IncludeStyle.cpp` | 0 | — |
| `src/clang/unittests/Basic/CharInfoTest.cpp` | 0 | — |
| `src/clang/unittests/Basic/FileEntryTest.cpp` | 0 | — |
| `src/clang/unittests/Basic/SanitizersTest.cpp` | 0 | — |
| `src/clang/unittests/Format/BracesInserterTest.cpp` | 0 | — |
| `src/clang/unittests/Format/BracesRemoverTest.cpp` | 0 | — |
| `src/clang/unittests/Format/DefinitionBlockSeparatorTest.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTest.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestCSharp.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestComments.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestJS.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestJava.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestJson.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestMacroExpansion.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestObjC.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestProto.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestSelective.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestTableGen.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestTextProto.cpp` | 0 | — |
| `src/clang/unittests/Format/FormatTestVerilog.cpp` | 0 | — |
| `src/clang/unittests/Format/IntegerLiteralSeparatorTest.cpp` | 0 | — |
| `src/clang/unittests/Format/MatchFilePathTest.cpp` | 0 | — |
| `src/clang/unittests/Format/NamespaceEndCommentsFixerTest.cpp` | 0 | — |
| `src/clang/unittests/Format/SortImportsTestJS.cpp` | 0 | — |
| `src/clang/unittests/Format/SortImportsTestJava.cpp` | 0 | — |
| `src/clang/unittests/Format/SortIncludesTest.cpp` | 0 | — |
| `src/clang/unittests/Format/UsingDeclarationsSorterTest.cpp` | 0 | — |

#### Liveness check

All 416 trace IDs matched one row each in their own unit. Exactly the five units with a changed sequence had a live held body. The 111 other units with definitions at the end had none.

Live counts among held bodies were 4/5 for `CodeGenOptions.cpp` (bodies 1, 4, 2, 13), 1/5 each for `FormatTokenLexer.cpp`, `MacroExpander.cpp` and `SortJavaScriptImports.cpp`, and 1/1 for `UnwrappedLineParser.cpp`. In all four Format units only body 9 was live. Its key `ad95744e6306635605a932bdea1609f2` was non-live in `FormatToken.cpp`.

No call in `HTMLRewrite.cpp` uses either cache default from `HTMLRewrite.h:80,87`. Lines 563 and 740 define the two functions. Lines 591 and 765 call their separate implementation helpers.

## Completeness assertion revision

Kiln `02af4b41b45f8978ff3ebc052ad908ec6e8d2f5a` was compared with
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222` on the same Slip source and commands.
The saved base survey contains 168 successful units. The 16 original
refusals are separate from all 168 and stayed outside the survey.

**Survey.** All 168 outcomes matched the base byte for byte after
excluding only the build-specific configuration digest. This includes
`order.sequence` and all 3,480,606 entity rows, including the three
non-live constructors in `HTMLRewrite.cpp`. The configuration digest
changed in all 168 headers.

**Single-unit parses.** 12/16 previously refused units parsed.
All three controls passed. The assertion build reproduced each result.

| Unit | First diagnostic |
|---|---|
| `clang/lib/Interpreter/CodeCompletion.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/lib/Interpreter/IncrementalParser.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/lib/Interpreter/Value.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |

**Held bodies.** With debug assertions and `KILN_TRACE_HELD_CONSTEXPR=1`,
the 168 survey captures matched the release captures including headers.
The table counts queued bodies by qualified name across those units,
the 16 separate cases and the three controls. Every definition logged
at the end matched a queued ID in the same unit.

| Qualified name | Survey | Separate cases | Controls | Example unit |
|---|---:|---:|---:|---|
| `std::default_delete<clang::CXDiagnosticImpl>::operator()` | 0 | 8 | 0 | `clang/tools/libclang/CIndex.cpp` |
| `std::default_delete<clang::ParentMapContext::ParentMap>::operator()` | 0 | 1 | 0 | `clang/lib/AST/ParentMapContext.cpp` |
| `std::default_delete<llvm::orc::LLJITBuilder>::operator()` | 0 | 7 | 0 | `clang/lib/Interpreter/CodeCompletion.cpp` |

## Part 2 (WP-6973)

Kiln `b3980bdbe67620c022c4f7344a12a959d49c2394` was compared with
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222` using Slip `97592faf4dd4770f1376b76501fbe1a0dba4e119`
and fresh stores for snapshot format 419. The original Slip build
stopped on two compile-time schema checks. For this probe only, the
expected hashes for `TemplateTables` and `Ast` came from this Kiln
build. All checks stayed enabled. No digest logic or dependency pin
was committed.

The saved base survey contains 168 successful units. The 16 original
refusals are separate from all 168 and stayed outside the survey.

**Survey.** All 168 outcomes matched the base byte for byte after
excluding only the build-specific configuration digest. This includes
`order.sequence` and all 3,480,606 entity rows, including the three
non-live constructors in `HTMLRewrite.cpp`. The configuration digest
changed in all 168 headers.

**Single-unit parses.** 16/16 previously refused units parsed.
All three controls passed. All 19 commands produced empty standard error.
The assertion build reproduced each result.

**Interpreter build check.** GCC 13 compiled `CodeCompletion.cpp`,
`IncrementalParser.cpp`, `Value.cpp` and `IncrementalCompilerBuilderTest.cpp`
with their GNU C++23 database flags. The four objects linked together
against the stand-in's GoogleTest archives and the installed Clang and
LLVM 19.1.7 shared libraries. The two `IncrementalCompilerBuilder` tests
passed. This was a separate GCC check. The stand-in lacked the full
static Interpreter target. GCC warned about array bounds in the
`IncrementalParser.cpp` build. The link used the system `libstdc++.so.6`
because the GCC 13 linker default lacked the C++ ABI version required
by the system Z3 library.

**Held bodies.** With debug assertions and `KILN_TRACE_HELD_CONSTEXPR=1`,
the 168 survey captures matched the release captures including headers.
The table counts queued bodies by qualified name across those units,
the 16 separate cases and the three controls. Each queued ID matched
one terminal event in the same unit.

| Qualified name | Survey | Separate cases | Controls | Defined at end | Unused default | Example unit |
|---|---:|---:|---:|---:|---:|---|
| `std::default_delete<clang::CXDiagnosticImpl>::operator()` | 0 | 8 | 0 | 8 | 0 | `clang/tools/libclang/CIndex.cpp` |
| `std::default_delete<clang::ParentMapContext::ParentMap>::operator()` | 0 | 1 | 0 | 1 | 0 | `clang/lib/AST/ParentMapContext.cpp` |
| `std::default_delete<llvm::orc::LLJITBuilder>::operator()` | 0 | 7 | 0 | 3 | 4 | `clang/lib/Interpreter/CodeCompletion.cpp` |

The trace marked these defaults unused.

- `clang/lib/Interpreter/CodeCompletion.cpp`
- `clang/lib/Interpreter/IncrementalParser.cpp`
- `clang/lib/Interpreter/Value.cpp`
- `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp`

## Part 1 again (WP-6967 rework)

Kiln `2172ccad633e23e0a0232fa088dc25e1bb528b3f` was compared with
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222` using Slip `97592faf4dd4770f1376b76501fbe1a0dba4e119`.
The rework used snapshot format 418, fresh stores and no saved preamble.
The saved base survey contains 168 successful units. The 16 original
refusals are separate from all 168 and stayed outside the survey.

**Survey.** All 168 outcomes matched the base byte for byte after
excluding only the build-specific configuration digest. This includes
`order.sequence` and all 3,480,606 entity rows, including the three
non-live constructors in `HTMLRewrite.cpp`. The configuration digest
changed in all 168 headers.

**Single-unit parses.** 12/16 previously refused units parsed.
All three controls passed. The assertion build reproduced each result.

| Unit | First diagnostic |
|---|---|
| `clang/lib/Interpreter/CodeCompletion.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/lib/Interpreter/IncrementalParser.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/lib/Interpreter/Value.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |
| `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp` | `bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'` |

**Comparison with Kiln main.** The same 16 cases and three controls
also ran with Kiln `81c9d17ead5e353773b2c8ccfa14ce7b51549afc`.
Main refused all 16 and accepted the three controls. The four remaining
diagnostics were identical to those from main. No unit accepted by main
was rejected by the rework. All 168 survey units succeeded.

**Held bodies.** With debug assertions and `KILN_TRACE_HELD_CONSTEXPR=1`,
the 168 survey captures matched the release captures including headers.
The table counts queued bodies by qualified name across those units,
the 16 separate cases and the three controls. Every definition logged
at the end matched a queued ID in the same unit.

| Qualified name | Survey | Separate cases | Controls | Example unit |
|---|---:|---:|---:|---|
| `std::default_delete<clang::CXDiagnosticImpl>::operator()` | 0 | 8 | 0 | `clang/tools/libclang/CIndex.cpp` |
| `std::default_delete<clang::ParentMapContext::ParentMap>::operator()` | 0 | 1 | 0 | `clang/lib/AST/ParentMapContext.cpp` |
| `std::default_delete<llvm::orc::LLJITBuilder>::operator()` | 0 | 7 | 0 | `clang/lib/Interpreter/CodeCompletion.cpp` |

## Part 2 again (WP-6973, new rule)

Kiln `e5ec9bd8c0c641d2c9f612167d49bce1f7f43573` was compared with
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222` using Slip `97592faf4dd4770f1376b76501fbe1a0dba4e119`
with fresh stores for snapshot format 419. The temporary build checked
`TemplateTables` and `Ast` against the hashes reported by this Kiln
revision. All schema checks stayed enabled. The four-slot release builds
omitted link-time optimization and debug symbols. The survey capture
hook only runs during survey jobs.
The saved base survey contains 168 successful units. The 16 original
refusals are separate from all 168 and stayed outside the survey.

**Survey.** All 168 outcomes matched the base byte for byte after
excluding only the build-specific configuration digest. This includes
`order.sequence` and all 3,480,606 entity rows, including the three
non-live constructors in `HTMLRewrite.cpp`. The configuration digest
changed in all 168 headers.

**Single-unit parses.** 16/16 previously refused units parsed.
All three controls passed. The assertion build reproduced each result.


**Comparison with main.** Kiln `81c9d17ead5e353773b2c8ccfa14ce7b51549afc`
refused the 16 cases and accepted all three controls on the same commands.
The new revision rejected no unit accepted by main.

**Interpreter build check.** GCC 13 compiled `CodeCompletion.cpp`,
`IncrementalParser.cpp`, `Value.cpp` and `IncrementalCompilerBuilderTest.cpp`
with their GNU C++23 database flags. The four objects linked together
against the stand-in's GoogleTest archives and the installed Clang and
LLVM 19.1.7 shared libraries. The two `IncrementalCompilerBuilder` tests
passed. This was a separate GCC check. The stand-in lacked the full
static Interpreter target. GCC warned about array bounds in the
`IncrementalParser.cpp` build. The link used the system `libstdc++.so.6`
because the GCC 13 linker default lacked the C++ ABI version required
by the system Z3 library.

**Held bodies.** With debug assertions and `KILN_TRACE_HELD_CONSTEXPR=1`,
the 168 survey captures matched the release captures including headers.
The table counts queued bodies by qualified name across those units,
the 16 separate cases and the three controls. Each queued ID matched
one terminal event in the same unit. Only a final `skipped` event
counts as left unmade. A preliminary `held-back` event does not
settle whether a body was eventually defined.

| Qualified name | Survey | Separate cases | Controls | Defined at end | Left unmade | Example unit |
|---|---:|---:|---:|---:|---:|---|
| `std::default_delete<clang::CXDiagnosticImpl>::operator()` | 0 | 8 | 0 | 8 | 0 | `clang/tools/libclang/CIndex.cpp` |
| `std::default_delete<clang::ParentMapContext::ParentMap>::operator()` | 0 | 1 | 0 | 1 | 0 | `clang/lib/AST/ParentMapContext.cpp` |
| `std::default_delete<llvm::orc::LLJITBuilder>::operator()` | 0 | 7 | 0 | 3 | 4 | `clang/lib/Interpreter/CodeCompletion.cpp` |

The trace marked the held check as skipped in these units.

- `clang/lib/Interpreter/CodeCompletion.cpp`
- `clang/lib/Interpreter/IncrementalParser.cpp`
- `clang/lib/Interpreter/Value.cpp`
- `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp`

## Lifetime-extended temporaries (WP-6973)

kiln 47283a86e5d1: 16 parse y, unmade checks 4 in CodeCompletion.cpp, IncrementalParser.cpp, Value.cpp, IncrementalCompilerBuilderTest.cpp (one each); 168 equal in full y (differing: 0, first row none); refused that main accepts 0

Kiln `47283a86e5d12073d2aa42dfd7233224c85cb41a` was compared with
`60cbf58e9be4cb9ad4a82b07219b06ce325ab222` using Slip `97592faf4dd4770f1376b76501fbe1a0dba4e119`
with fresh stores for snapshot format 419. The temporary build checked
`TemplateTables` and `Ast` against the hashes reported by this Kiln
revision. All schema checks stayed enabled. The four-slot release builds
omitted link-time optimization and debug symbols. The survey capture
hook only runs during survey jobs.
The saved base survey contains 168 successful units. The 16 original
refusals are separate from all 168 and stayed outside the survey.

All 168 outcomes matched the base byte for byte after
excluding only the build-specific configuration digest. This includes
`order.sequence` and all 3,480,606 entity rows, including the three
non-live constructors in `HTMLRewrite.cpp`. The configuration digest
changed in all 168 headers. No destructor row was added, removed or changed.

All 16 previously refused units parsed without diagnostics.
All three controls passed. The assertion build reproduced each result.

On the saved main comparison, Kiln `81c9d17ead5e353773b2c8ccfa14ce7b51549afc`
refused the 16 cases and accepted all three controls on the same commands.
The new revision accepted every unit in the tested set, so there were no new rejections.

With debug assertions and `KILN_TRACE_HELD_CONSTEXPR=1`,
the 168 survey captures matched the release captures including headers.
The table counts queued bodies by qualified name across those units,
the 16 separate cases and the three controls. Each queued ID matched
one terminal event in the same unit. Only a final `skipped` event
counts as left unmade. A preliminary `held-back` event does not
settle whether a body was eventually defined.

| Qualified name | Survey | Separate cases | Controls | Defined at end | Left unmade | Example unit |
|---|---:|---:|---:|---:|---:|---|
| `std::default_delete<clang::CXDiagnosticImpl>::operator()` | 0 | 8 | 0 | 8 | 0 | `clang/tools/libclang/CIndex.cpp` |
| `std::default_delete<clang::ParentMapContext::ParentMap>::operator()` | 0 | 1 | 0 | 1 | 0 | `clang/lib/AST/ParentMapContext.cpp` |
| `std::default_delete<llvm::orc::LLJITBuilder>::operator()` | 0 | 7 | 0 | 3 | 4 | `clang/lib/Interpreter/CodeCompletion.cpp` |

The trace marked the held check as skipped in these units.

- `clang/lib/Interpreter/CodeCompletion.cpp`
- `clang/lib/Interpreter/IncrementalParser.cpp`
- `clang/lib/Interpreter/Value.cpp`
- `clang/unittests/Interpreter/IncrementalCompilerBuilderTest.cpp`
