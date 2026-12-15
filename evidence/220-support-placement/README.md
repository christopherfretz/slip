# SupportTests placement repros

The round-1 census at Slip `7aa71e876` and Kiln `0bfbc5428` contains
9,612 refused cuts. These C++17 fixtures use the same placement and
external-macro neutrality queries, with full preprocessing records
and skipped include resolution.

Run `bash evidence/220-support-placement/run.sh` from a prepared checkout
with the pinned Kiln submodule present. The script uses `CARGO_TARGET_DIR`
when set and otherwise builds in a temporary directory.

## Conditional stream-header entry

The census attributed 92 first refusals to `raw_ostream.h:17`, 66 to
`raw_ostream.h:16` and 48 to `raw_os_ostream.h:16`. Examples are
`ConvertUTFTest.cpp` at `StringRef.h@778` and `raw_ostream.h@947`,
and `ScaledNumberTest.cpp` at `SmallVector.h@948`. GoogleTest's custom
`raw-ostream.h` enters the stream headers under `#if !GTEST_NO_LLVM_SUPPORT`.
The records include live duplicate directives whose bodies are skipped
by include guards.

`rule-e-conditional-then-guard` reduces this to `top.h` including `raw.h`
and then `target.h` under `#if !DISABLE_LLVM_SUPPORT`. `raw.h` includes the
guarded `target.h` first. The cut before the namespace member returns
`ConditionalEntry` on `raw.h:3` in every mode, without an A6 receipt.
An explicit empty else arm preserves the refusal. Removing the duplicate
include or making the first entry unconditional certifies in strict mode.
The presence-test control `#ifndef DISABLE_LLVM_SUPPORT` certifies with
A6 and yields the exact implicit-else receipt. The requested producer
check concerns the expression arm under observed configurations.

## GoogleTest export annotation

`gtest-port.h:830` accounts for 1,425 first
`A5ExternalMacro/Unknown(MacroAlias)` refusals across 25 cuts and 107
observers. A representative query is `VirtualFileSystemTest.cpp`
observer `7d0c9d0c90f7` at `gtest/internal/custom/gtest-printers.h@2437`.
The `_MSC_VER` arm is inactive, with both nested export branches skipped.
The read alternative defines `GTEST_API_` as a visibility annotation.
The per-command query returns `Unknown(MacroAlias)` for `GTEST_API_`
and proves the two shared-library flags head-neutral. The hub's closure
never receives those flags as proposed names.

`gtest-export` reproduces the unknown dependency from the nested skipped
`__declspec(dllimport)` and `__declspec(dllexport)` replacements.
Discovery returns `Ok` with A5 `Unknown` and no A6 receipt. An allowlist
containing the proven flag names still refuses. An exact receipt for the
inactive outer arm, or a typed proof that closes the replacement, would
allow the caller to qualify the cut.

## Format annotation and logging

`gtest-port.h:755` has 50 first refusals that name
`LLVM_BUILTIN_UNREACHABLE`, `format` and `nodiscard`. The last two are
already in the finalized fact request. Four additional refusals are
`Unknown(MacroAlias)`, all in `JSONTest.cpp` observer `fed037c715ae`
at `llvm/Testing/Support/Error.h` bytes 5718, 5766, 5767 and 5813.
At byte 5718 the exact producer and archived command reproduce the
unknown dependency with the locally proven names, including
`__MINGW_PRINTF_FORMAT`. The reduced `gtest-format` header certifies
with the known names `__MINGW_PRINTF_FORMAT` and `format`, so it is a
positive control. The four unknown rows still require the full command.

`gtest-port.h:1051` accounts for 37 first `R2UnstableMacro` refusals across
ten cuts and 16 observers. A representative query is
`VirtualFileSystemTest.cpp` observer `7d0c9d0c90f7` at
`llvm/Testing/Support/SupportHelpers.h@910`. The `!defined(GTEST_LOG_)`
arm is active and uses a raw `GTEST_##severity` paste. The per-command
query returns `Unknown(TokenPaste)`. The reduced `gtest-log` fixture
refuses in every mode. A6 supplies no waiver for the live paste.
Admitting it would require proof of the exact paste products and their
rescans at the actual calls.

All 10 split sessions certify with two checked sites each, across six
Demangle observers. There are no split hazard rows or verdict differences.
