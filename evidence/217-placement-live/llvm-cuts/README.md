# Original LLVM placement cuts (CACS at a live arm in a remote header)

LLVM 19.1.7 lib/Support. Each cut refuses `ConditionalArmChangesScope` on
Kiln `8cf3da2062fc765c0d761362501575eb3d2e9461` under strict placement,
A6 alone (`a6_observed_configurations`), and A6 with qualified A5 (allowlist
Owner, Pointer, gsl, nodiscard, visibility). Skipped-include resolution
(`pp_record_resolve_skipped`) is on. A5 discovery returns Ok with
`AssumedExternalMacros::Unknown` and no A6 dependency.

- `CommandLine.cpp`, cut at `llvm/Support/CommandLine.h` byte 1519: refuses at the
  generated `llvm/Config/abi-breaking.h` chain/arm byte 1754 (taken:
  `#if !(defined(_AIX) && defined(__GNUC__) && !defined(__clang__))`; else at 1889 not taken).
- `APFloat.cpp`, cut at `llvm/ADT/ADL.h` byte 496: same abi-breaking.h arm @1754.
- `Path.cpp`, cut at `lib/Support/Path.cpp` byte 6870: refuses at
  `llvm/Support/Compiler.h` chain/arm byte 11372 (taken:
  `#if LLVM_HAS_CPP_ATTRIBUTE(nodiscard) >= 201907L`; else at 11463 not taken).

Files: `compile_commands.json` (the three entries; `$LLVM_SRC` = llvm-project
source root, `$LLVM_BUILD` = the CMake build tree configured for lib/Support,
Release, clang 19 host compiler), `abi-breaking.h` (generated, from
`$LLVM_BUILD/include/llvm/Config/`). Reduced single-TU form of this class:
`visibility.cpp` in this directory.
