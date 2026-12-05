# WP-287 fix round 4 design stop

The two local fixtures in [attribute](attribute/) show a batched proof
accepting input that fails by itself. On #117 head `86f2ee88e`, the original
script and the scratch script both exit 0 for the pair and report two
changed bindings. Fixture A1 pushes a Clang attribute. A2 opens a declaration
and pops that attribute, which succeeds in the cohort. A2 alone exits 1 in
mode A with this diagnostic.

```text
./Probe-A2/main.cpp:2:15: error: '#pragma clang attribute pop' with no matching '#pragma clang attribute push'
```

Neither fixture body contains an include. Clang 19's `-MD -MF` output for
the successful scratch cohort contains only the harness and two local
files per fixture.

```make
cohort.o: cohort.cpp Probe-A1/proof.h Probe-A1/main.cpp Probe-A2/proof.h \
  Probe-A2/main.cpp
```

The proposed include-origin limit therefore leaves this pair eligible.
Changing when harness files are created also leaves the pair's inputs
the same. The only experiment changes were to add the three poison
tokens and ignore the exact prologue warning they introduce.
Clang 19.1.7 reports `cohort.cpp:1:41: warning: poisoning existing macro`
when the harness poisons `__COUNTER__`. The scratch script filters only
that harness diagnostic so the experiment can observe the normal proof
judge. There are no changes to #117.

## Replay

Run from the repository root with Clang 19. The replay prints each
script's exit status and diagnostics and retains the generated fixtures
under the given build directory. The tested compiler was Debian Clang
19.1.7 (3+b1) on aarch64 Linux.

```sh
python3 -I crates/slip_digest/tests/zz_review287fr4_stop/replay.py /build/wp287-fr4-stop
```

| Variant | Original cohort / A2 alone | Scratch cohort / A2 alone | Observation |
|---|---:|---:|---|
| `#pragma pack(push, 1)` and `pop` | 1 / 1 | 1 / 1 | The cohort refuses Clang's alignment-change warning at the harness include. Alone, A2's alignment assertion reads 4 instead of 1. |
| `#pragma pack(1)` and `pack()` | 1 / 1 | 1 / 1 | Same warning and isolated alignment error without using the pack stack. |
| `#pragma clang attribute push` and `pop` | 0 / 1 | 0 / 1 | Both cohort runs report two bindings. The isolated pop has no matching push. |
| A1's trailing `#line 501 "Probe-A2/entered"` | 0 / 0 | 0 / 0 | The changed presumed location at A1's end induces no observed difference in A2. |
| `_Pragma("clang diagnostic ignored …")` | 0 / 1 | 1 / 1 | Original cohort suppresses A2's macro redefinition error. Scratch dump refuses the poisoned token. |
| `_Pragma("import")` | 0 / 0 | 1 / 0 | Clang refuses the poisoned token in the scratch dump. This checks the spelling. |
| `_Pragma("push_macro(…)" )` | 1 / 0 | 1 / 0 | The existing poison refuses this expansion in both dumps. |
| `#pragma clang assume_nonnull begin` and `end` | 1 / 1 | 1 / 1 | Clang requires the region to end in A1's file before A2 can be entered. |
| `#pragma float_control(precise, on, push)` and `pop` | 0 / 0 | 0 / 0 | This pair has no observed cohort/isolated verdict difference. |
| `#pragma STDC FENV_ACCESS ON` and `OFF` | 0 / 0 | 0 / 0 | This pair has no observed cohort/isolated verdict difference. |
| `#pragma region` and `endregion` | 0 / 0 | 0 / 0 | This pair has no observed cohort/isolated verdict difference. |
