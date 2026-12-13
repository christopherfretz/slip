# Written sites behind internal ordinary-lookup ties

Link `export.rs` with `slip_model` and `slip_exec` from the existing `ee2a10248` probe build. Run it against the retained survey and the published `propagation.tsv` under `../propagation/hub`.

```sh
./s6-export "$MEASUREMENT_STORE" \
  evidence/200-root-census/propagation/hub/propagation.tsv \
  "$LLVM_SOURCE_ROOT" s6-sites.tsv
```

`LLVM_SOURCE_ROOT` is the `llvm` directory that contains `include/llvm`, `lib`, and `unittests`, as recorded by those survey observers. The exporter verifies the archived basis digest and the 4,263 internal pairs against the independent propagation replay. It emits the directed holder and candidate keys from each recorded kind-35 row, its corpus-relative source path and byte offset, the recorded input digest when present, and one witnessing observer. The upstream fact already coalesces some duplicate source sites. The output uses corpus-relative paths and never writes into the migration store.
