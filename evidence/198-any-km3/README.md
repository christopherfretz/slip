# BitmaskEnum any placement census

The diagnostic branch extends the M-4 measurement variant's Map with trace
output. It uses the exact WP-5220/WP-5230 preview pin. The same retained
projection used by the operator proof supplies the original observer's
checked projection. The diagnostic never supplies a claim, so the ordinary
identifier still follows the measurement variant's refusal path.

Use a scratch copy of the kept **M-4** run's migrate-store, including
blobs and Map shards. Keep the original source paths available. Set
`store`, `plan`, `transform` and `out` to the scratch migrate-store,
plan digest, run's transform digest and output directory. Set `survey`
to the kept initial `map.0.*.run` record. Use `basis.1`
for the first closed-world plan.

```sh
cargo build -p slip_cli --bin slip
target="${CARGO_TARGET_DIR:-$PWD/target}"
deps="$target/debug/deps"
mkdir -p "$out"
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  evidence/198-any-km3/replay.rs -o "$out/replay"
"$out/replay" --list "$store" "$plan" "$survey" > "$out/readers.tsv"
while read -r observer name; do
  "$out/replay" "$target/debug/slip" "$store" "$plan" "$store/basis.1" \
    "$transform" "$observer" llvm mason "$out/$observer" \
    > "$out/$name-$observer.out" 2> "$out/$name-$observer.trace"
done < "$out/readers.tsv"
rg '^any ' "$out" -g '*.trace'
```

The inventory reads the original survey's complete physical input list.
It includes a reader of BitmaskEnum.h whether or not that reader expands
the macro. Each trace counts the compiler's recorded macro definitions,
expansions and using-declarator rows. The result lists the KM-3 verdict
for every landing, the exact match to Kiln's written body range, and the
rooted `respell_admissible` answer. The row also reports the binding key
and whether its body and claim ranges agree. Publish the reader list and
trace files. The scratch output directories can contain local paths.
