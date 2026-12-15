# SupportTests placement census reductions

The reference census is `probes/220-census-support-r2` at `bf2facfed`.
It used Slip `45c4eb5c7` with Kiln `67235b9a0`. All positions are
zero-based byte offsets. The reduced queries use a single C++17 command
and test the boundary before `int moved();`. The allowlist-only probe
supplies names directly to Kiln so that the raw placement result can be
examined separately from the neutrality checks required by Slip.

Run `evidence/220-support-r2/run.sh reduced [gtest-include llvm-include generated-include]` from a
Slip checkout with the indicated Kiln pin initialized. Set `CHECK_CLANG`
to a compiler such as `clang++-19` to also syntax-check the sources.
For the optional GoogleTest case pass the upstream include directory
(`third-party/unittest/googletest/include`), LLVM's `llvm/include`, and
the build's generated `include` directory.

## Compiler.h:246, noinline annotation

There are 447 hazards, 363 first unwaived. One witness is
YAMLIOTest.cpp (`2c39cbef2d33`), YAMLTraits.h at byte 10804. The taken
arm of Compiler.h at byte 8271 defines the annotation as
`__attribute__((noinline))`. A skipped `_MSC_VER` arm defines it as
`__declspec(noinline)`. The two copied annotation patterns in
`noinline-declspec` reproduce `Unknown(MacroAlias)` on the first chain.
The second pattern uses a wrapper around `__has_attribute(noinline)`, as
GoogleTest does. Blanking only the skipped `__declspec(noinline)` gives
Known(`noinline`) and a successful placement query with that name supplied.

In the exact one-command replay, the same byte-preserving substitution
(`SLIP_CENSUS_OVERLAY=noinline-blank`) certifies YAMLTraits.h@10804 with
the per-command neutral names. Both -1793 at `83f0916e2` and -1789 at
`8255e71b7` still refuse at Compiler.h@8271 for the original four
YAMLIOTest cuts (YAMLTraits.h@10804, Allocator.h@14531, SourceMgr.h@851,
MemoryBufferRef.h@658). WP-5309 recognizes DLL import/export and default
visibility annotations. This shape needs the separate noinline proof.

## DataTypes.h:45, inactive AIX undefinitions

There are 133 hazards, all behind other first refusals. ScaledNumberTest.cpp
(`5fd696f7d270`) reports the class at raw_ostream.h@947, SmallVector.h@948,
StringRef.h@778 and DenseMapInfo.h@1610. In `datatypes-aix-undef`, the
skipped `_AIX` arm undefines the two system integer limit macros.
The live command uses the system definitions, with guarded fallbacks later
in the header. Placement discovery is Unknown and the allowlist refuses
with `UndefRedefChain` at the AIX opener and no A6 receipt. Removing
only the skipped undefs gives a Known dependency and the raw placement
allowlist query certifies. An A6 proof needs to show the undefinitions
are inactive for every relevant command and leave a live undefinition
subject to the ordinary checks.

## AArch64TargetParserDef.inc:3, repeated X-macro include

All 18 hazards are first unwaived in one AArch64TargetParser.cpp observer
(`26b2e375e9be`). Examples include AArch64TargetParser.h@3262,
Debug.h@1507, Format.h@4328 and Twine.h@656. One reduced generated include
defines an empty function-like callback when absent, invokes it and
undefines it. A second include supplies an enum callback before rereading
the same file. The first guard is actually taken, discovery remains
Unknown, and allowlist placement refuses with `UndefRedefChain`.
A proof must model the actual expansion and macro state per inclusion,
including the live undefinition and caller-supplied replacement.

## gtest-port.h:1195, skipped AutoHandle annotation

All 1934 reports for this opener have both an A6-waived A5 row and an
unwaived R2 row. On `67235b9a0`, including just gtest-port.h before
the target declaration reproduces the R2 report. The exact observer
VirtualFileSystemTest.cpp (`7d0c9d0c90f7`) reproduces it at
SupportHelpers.h@910. In an exact byte-preserving overlay,
`SLIP_CENSUS_OVERLAY=gtest-blank-api` blanks `GTEST_API_` in the
skipped `class GTEST_API_ AutoHandle` head and removes the :1195 R2
report. Other gtest hazards still refuse the cut. Changing only the
condition to a padded `#if 0` (`gtest-closed-arm`) retains :1195 R2.
The class head's annotation is the trigger. This witness is separate
from the live `GTEST_LOG_(FATAL)` paste at :1051.

## Rule E leaf comparison

The ordinary placement verdict on -1789 (`8255e71b7`) certifies the
ConvertUTFTest.cpp cuts raw_ostream.h@947, StringRef.h@778 and
DenseMapInfo.h@1610. They had Rule E refusals on the census producer.
The new A6 receipt identifies the inactive implicit else of
custom/raw-ostream.h. On FileCollectorTest.cpp, MemAlloc.h@3194 and
@848 stop first refusing Rule E and first refuse a gtest scope hazard.
Four ScaledNumberTest.cpp discovery queries stop first refusing Rule E
and reach DataTypes.h:32. The allowlist query on this standalone branch
first hits an earlier Compiler.h A5 hazard. -1793 alone (`83f0916e2`)
leaves the sampled Rule E refusals.

## Exact replay

Generate a Slip plan with `slip plan --closed-world --db compile_commands.json`
from the LLVM compile database, then pass the generated plan file to the
runner. Set `LLVM_SOURCE` to LLVM's outer source checkout for an overlay.

```sh
evidence/220-support-r2/run.sh exact "$plan" YAMLIOTest.cpp YAMLTraits.h:10804
evidence/220-support-r2/run.sh exact "$plan" ScaledNumberTest.cpp SmallVector.h:948
evidence/220-support-r2/run.sh exact "$plan" AArch64TargetParser.cpp AArch64TargetParser.h:3262
evidence/220-support-r2/run.sh exact "$plan" VirtualFileSystemTest.cpp SupportHelpers.h:910
evidence/220-support-r2/run.sh exact "$plan" ConvertUTFTest.cpp raw_ostream.h:947 StringRef.h:778 DenseMapInfo.h:1610
evidence/220-support-r2/run.sh exact "$plan" FileCollectorTest.cpp MemAlloc.h:3194 MemAlloc.h:848
```

The two individual Kiln leaves lack the census API. For leaf comparisons,
use this same runner from a Slip checkout without census wiring
(`76b3bd1d2` locally), pin the target Kiln leaf, and set
`PLACEMENT_CENSUS=0`. That path prints the authoritative refusal and
its original conditional location.
