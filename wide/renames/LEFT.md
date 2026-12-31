# Places that still have an old name

Slip renames what a reader of this database parses. These places are of the renamed entities, but no unit
of the stand-in's build parses them (x86_64 with SSE4.2, `NDEBUG`). They were left as they are; nothing was
changed by hand.

| Place | Why no reader has it | Breaks |
|---|---|---|
| `lib/Lex/ModuleMap.cpp:480, 481, 482, 485` (`Module`) | in `#ifndef NDEBUG` | a build with assertions |
| `lib/Lex/ModuleMap.cpp:946`, `lib/Serialization/ASTReader.cpp:4268` (`Module`) | argument of `assert`, dropped | a build with assertions |
| `lib/Lex/Lexer.cpp:2941` (`isASCII`) | in the `#else` of the SSE2 and AltiVec code | a build without SSE2 and AltiVec |
| `tools/clang-format/fuzzer/ClangFormatFuzzer.cpp:20` (`format`) | the file is not in the database | a build with that fuzzer |

Checked with GCC 13, `-fsyntax-only`, by `check-left.py`: with `-UNDEBUG` the units `ModuleMap.cpp` and `ASTReader.cpp`, and
with `-U__SSE2__ -U__SSE4_2__` the unit `Lexer.cpp`, have no error before the renames and have errors after them, all at these places.
As built, `ModuleMap.cpp` has none. The fuzzer was not compiled; that row is from reading it.

The next pass over all of clang has the same configuration, so by this it does not meet them. A build with
assertions of the renamed tree needs at least these six places of `Module` first. Only the units named here were checked in that way.

The other places that the tool lists as left are not of the renamed entities (`llvm::TargetOptions` in
`lib/Interpreter/Wasm.cpp`, members called `Module`, strings and `std::format` rows in `StdSymbolMap.inc`, a test's name).
Comments and `docs/` still have the old names too.
