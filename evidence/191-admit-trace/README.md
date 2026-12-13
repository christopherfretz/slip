# D-1 admit diagnostics

This measurement branch preserves the typed `NsViewError` at
`admit_moved` and reports the expected-binding and candidate gates for the
same physical name. It enables the trace through `SLIP_D1_ADMIT_TRACE=1`.
The trace leaves spelling and pin decisions unchanged.

Use the exact saved fold basis, transform, observation command and source
tree. Build with the public Kiln gitlink from WP-5218.

```sh
cargo build -p slip_cli --bin slip
admit_deps=target/debug/deps
admit_exec=$(ls -t "$admit_deps"/libslip_exec-*.rlib | head -1)
admit_model=$(ls -t "$admit_deps"/libslip_model-*.rlib | head -1)
rustc --edition 2024 -L "dependency=$admit_deps" \
  --extern "slip_exec=$admit_exec" --extern "slip_model=$admit_model" \
  evidence/191-admit-trace/replay.rs -o /tmp/d1-admit-replay
```

Run against a copy of the kept migrate store with its blobs and survey
shards. The worker publishes a scratch round and writes its new site
reports into the output directory. Use one observer per command and route
stderr into that observer's trace file.

```sh
/tmp/d1-admit-replay /absolute/path/to/slip "$admit_store" "$admit_plan" \
  "$admit_store/basis.1" "$admit_transform" "$admit_observer" llvm mason \
  "$admit_output" 2> "$admit_trace"
```

Use a separate build target for this branch, or set the paths to its
actual Cargo target directory. Only one matching version of each Rust
library should be present in the selected dependency directory.

The two measured stores use these starting observers.

- `tp.dependency-stays`, plan `48d3451928466a2f302000db0a0b7e403f251b9216cd3d088ea9987a4e1a8045`.
  `TargetParserTest.cpp` is `7e7b61cf8a09d746b22186b04d34554150b60ae4bcba9228714c57091c2d99eb`.
- `lib-support-slice`, plan `81418b2ea486b86201d17498f616ed3f25663f243b96be87fdf5eba405631fd1`.
  `YAMLParser.cpp` is `9e8008fb04c8b26236c45186365e65d85590f4efd8e64fd4dccf0435a6e85e0b`.
  `CommandLine.cpp` is `98fdfbdac38a672984f37126412993a162ee7b9130d93d72c453340de6e23c3a`.

Join `d1-admit-query` and `d1-admit-offer` rows by observer, source path
and byte range. Resolve the trace path against the observation command
when joining to canonical paths in the edit set. One range can be queried more than once by a
spelling ladder. `binding=false` indicates that the expected-binding gate
supplied no obligation. `binding=true` with `offer=false` keeps the actual
rung refusal reasons. A reader offering a candidate can still lose at the
physical join. Compare reader offers before treating a range as a Kiln gap.

The smoke input is the guarded reopening from `wp306_routes`. Compile
`smoke/owned.cpp` with Clang 19 and the `smoke` include directory, then run
`slip migrate run --from legacy --to acme` with the C++ source owned,
`lookup.h` read-only and `--judge-rounds 4`. The serialized basis replay
reports `NotPlainText` on the guarded reopening and three tier-0
`binding=true offer=true` refusals. The migration's only pass certifies all
three by post-parse lookup, with zero unattributed observers. The smoke
checks the instrumentation and replay protocol. It gives no corpus count
for this producer error.

## C-1 comparison on the same saved basis

The 100 observer-range readings in `c1-cohort.tsv` come from
`probes/191-admit-trace-hub` at `7b8c2dfa5`. They cover the 52 bound
`MacroStateDiffers` nonoffers in the two slice readers and all 48 distinct
`PositionBuiltin` query ranges in TargetParserTest. In the same three
one-observer replay commands, set `SLIP_D1_C1_TRACE=1` and name the stderr
files `slice-CommandLine.trace.gz`, `slice-YAMLParser.trace.gz` and
`tp-TargetParserTest.trace.gz` after compressing them.

The probe builds the C-1 in-place session from the saved D-1 plan's blocks
and U1 decisions at Kiln `e6c169b5f`. It uses the retained-opening and
split-segment constructors, checks a retained directive that the projection
would retarget, and asks Kiln to certify the ordinary-name spelling as
written, relative or rooted. Type and expression sites use the same
anchor and splice checks as the existing spelling. Declarator and head
sites are identified separately because they need their own placement
proof. Multiple answers for a range remain separate. The replay does not
alter any claim or run the C-1 fold.

```sh
python3 evidence/191-admit-trace/compare-c1.py \
  slice-CommandLine.trace.gz slice-YAMLParser.trace.gz tp-TargetParserTest.trace.gz
```

The summary counts projection-certified ranges and their distinct
`--from` namespace-scope holder and found keys. These are affected keys
from the replayed readers. A global pin can be released only if all its
readers and other pin reasons permit it. A missing row is tracked
separately from a refusal. Match keys against the original fold's
`pins-explain.1` to distinguish adopted keys from potential subjects.

In the existing guarded-reopening smoke replay, set
`SLIP_D1_C1_TRACE=all` to bypass the LLVM cohort filter. The comparison
certifies two rooted types and one relative expression whose original
cut-and-paste query refused. The original and traced `.sites` and
`.judge` output files match byte for byte.

The opening selection matches the parked C-1 branch at `0f12a46ee`.
It leaves a refused whole root opening in the old namespace. A refused
nested opening whose owner is moving or unknown still blocks the session.
The comparison lists those opening offsets in its refusal. The first
comparison at `e6040eaa4` used D-1's broader guard, which stopped before
Kiln whenever the observer had any block refusal.

To exercise the difference, insert these lines after the include in the
guarded-reopening smoke input and replay the first basis:

```cpp
#define OPEN_LEGACY namespace legacy {
OPEN_LEGACY
int other() { return 1; }
}
```

The first round reports `macro_body` for the added opening. The C-1
comparison still certifies the same two rooted types and one relative
expression at the separate plain opening. The traced and untraced
site files match byte for byte.
