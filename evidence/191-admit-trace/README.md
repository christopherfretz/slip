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
