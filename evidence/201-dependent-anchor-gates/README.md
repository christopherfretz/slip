# Remaining anchors on public Kiln WP-5231

Replays round 1 of retained Slip `18c0df5b1` on public Kiln `d52e3d1b9`
against the actual migration basis. This trace records the projection
construction error, if any, the raw definition query, the anchor's
written geometry and the reader's final P0/offer status. The three
watched ranges are the dependent `llvm::map_range` calls in the first
and second range helpers and the `hash_combine_range_impl` call. The
standalone and four-reader candidate-only checks are recorded in
`probes/198-unpin-root-census`, which also has the old-pin tally.

Use the full retained migration store in a scratch copy and the
original LLVM source/build tree. Set `plan` and `transform` to the
hex digests of the plan and transform files in that store.

```sh
cargo build -p slip_cli --bin slip
target_dir="${CARGO_TARGET_DIR:-target}"
deps="$target_dir/debug/deps"
probe=evidence/201-dependent-anchor-gates
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  "$probe/replay.rs" -o /tmp/replay-public-dependent-key
mkdir -p "$out"
/tmp/replay-public-dependent-key "$target_dir/debug/slip" "$store" \
  "$plan" "$transform" "$probe/pins.tsv" "$out" 2 > "$out/coverage.tsv"
rg --no-filename '^(dependent-site|identity-move)[[:space:]]' "$out"/round-1/*.trace \
  | sort | uniq -c > "$out/gates.txt"
```

The replay compares original and current parse inputs by path, size and
content digest. It normalizes the installation location of identical
Kiln resource headers. The per-reader trace filename is the observer
digest. Only the filtered gate lines and coverage TSV are intended for
publication.
