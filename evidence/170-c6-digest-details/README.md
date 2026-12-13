# Trace C-6 digest differences on the retained slice image

This probe reads the exact pre/post image of the C-6 freeze `4970f1bd7`
on Kiln `fdcf66c97`. It runs 14 existing verify jobs over a scratch copy
of the retained `verify-store`, one representative observer per changed
or derived-changed digest group, with overlaps coalesced. It requires
the retained hub source and build tree. The verifier checks each result
against the original shard's pre binding, translation-unit digest and
complete set of finding identities. Any difference stops the replay.

```sh
cargo build -p slip_cli --bin slip
target_dir="${CARGO_TARGET_DIR:-target}"
deps="$target_dir/debug/deps"
probe=evidence/170-c6-digest-details
rustc --edition 2024 -L "dependency=$deps" \
  --extern "slip_model=$(ls -t "$deps"/libslip_model-*.rlib | head -1)" \
  --extern "slip_exec=$(ls -t "$deps"/libslip_exec-*.rlib | head -1)" \
  "$probe/replay.rs" -o /tmp/replay-c6-digest
/tmp/replay-c6-digest "$target_dir/debug/slip" "$store" 1 \
  "$probe/observers.txt" "$out" > "$out.coverage.tsv"
rg --no-filename '^c6-detail[[:space:]]' "$out"/*.trace | sort -u > "$out.digest-details.tsv"
```

The filtered lines contain the first differing digest-stream offset,
unit classes, substitution section if known, neighbouring references,
and references unique to an image. The presence of a reference in one
stream alone does not prove a changed selected callee. Match the trace
to the original report, the edit, and the binding evidence for the site.
Publish only the filtered lines and the coverage TSV.
