# WP-5271 placement repros

Kiln `abe2c63391b2eccadbfb3ff006921802c42b57c3`, C++17. Each query
targets the first byte of `int stay();` in `legacy`.
`repro.rs` prints file, byte, TU-wide answer, and answer scoped to
the `legacy` opening. Clang 19 and GCC 14 accept every fixture,
including the alternate configurations listed below.

| Fixture | Observed TU-wide | Observed scoped | Expected |
| --- | --- | --- | --- |
| `attribute.cpp` | `ConditionalArmChangesScope(43,43)` | OK | Both OK |
| `attribute-direct.cpp`, `attribute-unused.cpp` | OK | OK | Both OK |
| `visibility.cpp` | `ConditionalArmChangesScope(80,80)` | OK | Both OK |
| `visibility-direct.cpp`, `visibility-unused-feature.cpp` | OK | OK | Both OK |
| `extern-cxx.cpp` | `ConditionalArmChangesScope(0,0)` | `ConditionalArmChangesScope(49,49)` | Both OK |
| `extern-cxx-skipped.cpp` | `ConditionalArmChangesScope(18,18)` | `ConditionalArmChangesScope(18,18)` | Both OK |
| `extern-cxx-unconditional.cpp` | OK | OK | Both OK |
| `scope-hazard.cpp` | `ConditionalArmChangesScope(0,0)` | `ConditionalArmChangesScope(0,0)` | Both refuse |

The attribute case mirrors `Compiler.h` byte 11372. A use of `ATTR`
is needed to reproduce the refusal. Both alternative replacement lists
are head-neutral. The direct builtin condition certifies the same cut.

The visibility case mirrors the guard in generated `abi-breaking.h`
at byte 1754 and the feature test in `Compiler.h`. The AIX conditional
and use certify when the earlier feature test is removed. The failure
requires a wrapper for `__has_cpp_attribute` and the exact argument
`gnu::visibility`, which shares `visibility` with the later GNU
attribute. Calling the builtin directly or using `gnu::unused`
certifies the same shape. Both VIS replacement lists are head-neutral
under the assumptions of this fixture.

The paired `__cplusplus` guards mirror the fallback ASan declaration in
`Compiler.h` at byte 15670. With no intervening definitions, the guards
make the braces either both present or both absent. Clang accepts
`-U__cplusplus` with a warning and GCC accepts it. Both placement
queries still refuse with that switch. The compiler invariant alone
would need a premise covering explicit undefinition. A proof of the
matched conditions also covers this control. The whole pair inside the
skipped ASan arm still refuses. With `-DASAN_BUILD`, the scoped witness
is byte 67, the closing conditional. Both alternate invocations pass
Clang and GCC syntax checks.

The negative control defines a namespace opener and closer. With
`-DALT`, `legacy` is inside `hidden`. The same physical cut therefore
has different enclosing namespaces. Both queries refuse with and
without `-DALT`.

## Related historical witnesses

`extern-cxx-macro.cpp` mirrors the paired linkage macros in
`llvm-c/ExternC.h` at byte 1426. Both queries refuse with chain and arm
byte 0. Clang and GCC accept the pair. Both cuts should certify when
the opener and closer read the same conditional without intervening
writes, including the configuration where both expansions are empty.

`numeric-scope.cpp` demonstrates the danger of treating all conditionally
defined value macros as head-neutral. Its test of `UINT64_MAX` allows
an external definition under A3'. The TU-wide query refuses in the
ordinary configuration; the scoped query succeeds. Both compilers accept
the alternate flags `-DALT '-DUINT64_MAX=0; namespace hidden {'`,
which put `legacy` under `hidden`. Both queries refuse in that reading.
`epoch.cpp` reproduces the same numeric use inside a skipped arm,
matching the `EpochTracker.h` witness. Both queries refuse at the
`#if ABI_CHECK` at byte 73 without flags. `-DABI_CHECK=1` exposes the
original `UINT64_MAX` conditional at byte 0 in the TU-wide answer.

`pathmax-exact.cpp` reproduces the `Path.inc` witness with the
`PATH_MAX` definedness test around the Hurd and z/OS alternatives.
The TU-wide query refuses at chain and arm byte 43. The scoped query
certifies. Removing the outer test makes both queries certify.

`unreachable-exact.cpp` reproduces the ErrorHandling.h conditional
under `-DNDEBUG`. The TU-wide query refuses at chain and arm byte 224,
and the scoped query certifies. Adding `-DLLVM_UNREACHABLE_OPTIMIZE=1`
leaves the answers identical. The macro alternatives include a guarded
external dependency and a `do` body. An attribute-only proof does not
cover this case.

`conditional-entry.cpp` mirrors the conditional includer of Demangle.h
and a second macro-spelled include, with a strict guard in its header.
With `-DBASE_ENTRY`, the TU-wide query returns `ConditionalEntry` for
`conditional-entry.h`, and the scoped query certifies byte 63. The
alternate flags `-DUSE_BACKTRACE '-DBACKTRACE_HEADER="conditional-entry.h"'`
enter the same file inside a different namespace. Both queries return
`OpeningSpansFiles` in that reading. Clang and GCC compile both readings.

Build the replay against the same checkout's `slip_kiln` and
`kiln_driver` rlibs, then invoke
`repro SCRATCH evidence/194-wp5271-repros/attribute.cpp`. Any remaining
arguments are compiler flags for that observer.
