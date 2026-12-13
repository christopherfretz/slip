# Dependent key at the `make_second_range` call site

The written reference is to `llvm::map_range` in the body of
`llvm::make_second_range`. `STLExtras.h:53131..53146` is its exact whole-name
byte extent. The pin attaches both entities.

## Standalone Kiln query

Compile `query.rs` against the active Kiln build and run it on `probe.cpp`.

```sh
cargo build -p kiln_driver
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
rustc --edition 2024 -L "dependency=$deps" \
  --extern "kiln_driver=$(ls -t "$deps"/libkiln_driver-*.rlib | head -1)" \
  evidence/198-dependent-key/query.rs -o /tmp/dependent-key
/tmp/dependent-key evidence/198-dependent-key/probe.cpp
```

The exact same source yields `Err(Unkeyable)` on preview Kiln `55ba241ca`
and `Closed(1)` on public Kiln `d52e3d1b9`. All three queries agree.
The four real LLVM observers yield the same change for the plain
definition set and the projection moving only the recorded candidate.
The logs sit beside the input. These results cover the key query.
Slip's full migration projection and joined site have further gates.

## Count on the retained YAML IO unpin store

This diagnostic branch logs stages without changing claim or offer behavior.
Use the retained store for Slip `d62ea0401`, Kiln `55ba241ca`. Work on a
copy because the replay worker publishes new scratch Map shards. Keep the
same source, build files, and environment that produced that store. The
published archive has the EDTS and basis but lacks the necessary Map shards
and blobs.

The checked-in `pins.tsv` joins each key's adoption round against that
round's EDTS and pin explanation, with stable LLVM-relative paths. The
tally joins traces at the exact recorded range and round. The replay checks
reader coverage and compares each parse input path, size, and digest to
Map 0. Only the installation prefix of Kiln resource headers is ignored.

```sh
export SLIP_PROBE_YAML_IO_UNPIN=1
cargo build -p slip_cli --bin slip
target_dir="${CARGO_TARGET_DIR:-target}"
deps="$target_dir/debug/deps"
probe=evidence/198-dependent-key
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  "$probe/replay.rs" -o /tmp/replay-dependent-key
plan=9a90fb6a32769efc6e6c60532f35a1aba2ad380f104f2eaf1d7d09adf64d61fb
transform=89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461
mkdir -p "$out"
/tmp/replay-dependent-key "$target_dir/debug/slip" "$store" "$plan" "$transform" \
  "$probe/pins.tsv" "$out" 2 > "$out/coverage.tsv"
python3 "$probe/count.py" "$probe/pins.tsv" "$out" "$out/coverage.tsv" > "$out/results.tsv"
```

Report the number of distinct adopted keys with a matching typed
`Unkeyable` observation. A physical refusal can pin multiple keys. An
`anchor_unnamed` row by itself provides no typed refusal evidence.
Publish only the normalized TSV and filtered trace lines. Raw worker
outputs, sites, shards, and other inputs may contain local paths.
