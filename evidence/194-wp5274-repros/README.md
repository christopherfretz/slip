# WP-5274 placement readback

Slip probe `fee84cac0862d5ca1b3ae9600cb00b07e980f2ad`, Kiln
`588353681a9ca728ff9da964be4c3a94bba45739`. The probe reads A5 from
`SLIP_PROBE_PLACEMENT_A5`. Only `1` enables it. A native migration of
a mixed namespace after a guarded `UINT64_MAX` use confirms the switch.
Unset and `0` both refuse the cut. `1` moves the function, with
`rounds[].placement_assumptions.a5_external_defs_neutral = 1`.

## Historical cuts

The replay reparses ten LLVM observers and queries the same 450 observer/cut
pairs from the original -194 placement traces at `probes/194-replay-out
0f1a8c9cd`. It uses the original plan
`0912a2213faafbc24d0393c8cd3e2bd6290faa96e51491a7c6c3cfd03aea5c0d`
and local LLVM checkout `cd708029e`. Counts are query rows.

| Query | A5 | OK | Scope change | Conditional entry | Unknown text |
| --- | --- | ---: | ---: | ---: | ---: |
| TU-wide | OFF | 22 | 426 | 2 | 0 |
| TU-wide | ON | 286 | 162 | 2 | 0 |
| Scoped | OFF | 251 | 197 | 0 | 2 |
| Scoped | ON | 420 | 28 | 0 | 2 |

TU-wide A5 ON scope-change witnesses are `llvm-c/ExternC.h:1426` (108),
`llvm/Support/Compiler.h:11372` (50), `Unix/Path.inc:14778` (2), and
generated `abi-breaking.h:1754` (2). The two entry refusals are the
`Demangle.h` cuts at bytes 1249 and 1327. Scoped A5 ON scope-change
witnesses are the same ExternC (20), Compiler (6), and Path (2)
conditionals. The scoped unknown-text rows are cuts 9099 and 9511 in
`AMDGPUMetadata.cpp`. These counts cover the historical cut set. Fresh slice and SupportTests runs qualify completeness.

## Fixtures

Each query is at the first byte of `int stay();`. Each result below
repeats with A5 OFF and ON unless specified.

- `extern-pragmas.cpp` reproduces the ExternC refusal at chain/arm byte
  175 and cut 386. Both queries refuse. The useful discriminant is
  nested helper aliases in the paired linkage macros. Removing only the
  two pragmas, as in `extern-no-pragmas.cpp`, still refuses at 110.
  `extern-paired-twice.cpp` provides the control with directly spelled
  paired linkage macros. Both queries accept with `R1-paired-chains`.
  In these fixtures, the nested aliases are fully defined before their
  paired uses. Both linkage delimiters occur together or are both empty.
- `path-switch.cpp` mirrors the GNU/Hurd test in `Unix/Path.inc`.
  The outer-scope and TU-wide queries at 237 both refuse at chain/arm
  96 with and without `-D__GNU__`. Both arms of the condition enter the
  same statement and brace depth. The shared switch body closes the
  brace before the queried cut. `path-whole-switch.cpp` uses a
  complete assignment in each arm and opens the switch after `#endif`.
  Both queries accept at 267 in both modes.
- `ctor-include-order.cpp` reduces the remaining Compiler.h witness to
  `StringMap.h` followed by `Threading.h`. Both queries at byte 87 refuse
  at `Compiler.h` byte 11372, the `LLVM_CTOR_NODISCARD` condition.
  The typed trace classifies the hazard as `OpenByTest` with A5
  inapplicable. With only `StringMap.h` the OFF run still reports 11372
  and the ON run accepts. With only `Threading.h`, or with the includes
  reversed, both modes refuse at generated `abi-breaking.h` byte 1754.
  Its inner AIX condition defines `LLVM_HIDDEN_VISIBILITY`. The earlier
  standalone attribute and visibility reductions both certify on 5274.
- `yaml-trait.cpp` uses the LLVM corpus header to reproduce the two AMDGPU
  answers. The cut at 130 returns TU-wide
  `ConditionalArmChangesScope(1754,1754)` from the generated ABI header
  and scoped `UnknownText`. The diagnostic replay locates the scoped
  refusal in the enclosing opening's R4 gap `[799,816)` in the
  original source. Byte 799 is immediately after the final
  `LLVM_YAML_IS_SEQUENCE_VECTOR(...)` invocation and byte 816 is the
  outer namespace brace.
- `conditional-entry.cpp` carries the real alternate entry control.
  With `-DBASE_ENTRY` it returns TU-wide `ConditionalEntry` and
  scoped OK. With `-DUSE_BACKTRACE -DBACKTRACE_HEADER='"conditional-entry.h"'`
  the same header is entered from a different namespace. Both
  queries refuse; the alternate entry changes the enclosing scope.

## Running

Build `slip_kiln`, `slip_model` and `kiln_driver` from this checkout.
Link `repro.rs` with the `slip_kiln` and `kiln_driver` rlibs, then run
`repro SCRATCH SOURCE [CXX_FLAG ...]`. The runner requests C++17 and
placement records from Kiln. Set `KILN_RESOURCE_DIR` to the checked-out
Kiln resource directory. The fixtures using corpus headers take
`-I CORPUS/src/llvm/include -I CORPUS/build/include` with the generated
config headers from the original configured build.

`replay.rs` additionally links `slip_model`. Run
`replay PLAN TRACE_DIR LOCAL_CORPUS_ROOT RETAINED_CORPUS_ROOT` twice,
with A5 off and on. The trace archive contains the `round-1` through
`round-3` directories. Pass the old absolute corpus prefix as
`RETAINED_CORPUS_ROOT` to relocate the observer commands. Use the same
LLVM revision and generated headers as the historical plan.
