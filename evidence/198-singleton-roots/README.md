# Singleton pin effects in the YAML IO unpin run

Use the full retained migration store for Slip `d62ea0401`, Kiln
`55ba241ca`, published without its migration blobs and shards at
`probes/198-unpin-slice-store` `68e487b72`. The replay first checks round
five's exact basis digest and its 1,343 movers, 1,494 owned stayers and 271
pins. It folds with no refusal pins, then once for each individual pin. No
C++ parse or edit application occurs.

```sh
cargo build -p slip_reduce -p slip_exec
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
probe=evidence/198-singleton-roots
keys=evidence/198-dependent-key
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  --extern "slip_reduce=$(ls -t "$deps"/libslip_reduce-*.rlib | head -1)" \
  "$probe/replay.rs" -o /tmp/yaml-io-singletons
/tmp/yaml-io-singletons "$store" 2 > "$out/singletons.tsv" 2> "$out/singletons.log"
python3 "$probe/summarize.py" "$out/singletons.tsv" "$keys/pins.tsv" \
  "$out/results.tsv" > "$out/singleton-roots.tsv"
```

Pass the optional last argument only after the dependent-key tally writes
`results.tsv`. The summary ranks roots that on their own hold `yaml::IO`,
shows each root's overlap with the owned stayers held by any such root, and
joins the first-adoption reasons and sites. A blank typed-evidence column
means there is no matched `Unkeyable` observation in the supplied tally.
The pinned run had no judge pass in any round that added pins. The singleton
fold measures sufficiency, and combinations of roots may also produce
holds through rules with multiple inputs.
