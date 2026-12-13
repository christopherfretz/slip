# Trace C-6 digest differences on the retained slice image

This probe reads the exact pre/post image of the C-6 freeze `4970f1bd7`
on Kiln `fdcf66c97`. It runs 14 existing verify jobs over a scratch copy
of the retained `verify-store`, one representative observer per changed
or derived-changed digest group, with overlaps coalesced. It requires
the retained hub source and build tree. Set `KILN_RESOURCE_DIR` to the
original resource directory, as recorded in the original Verify shard's
inputs. Kiln can otherwise find identical builtin headers at the checkout
that built the replay. The TU digest includes absolute group paths. The
scratch store can be at a different path.

The replay checks each result against the original shard's input paths
and content, pre binding, TU digest and complete set of finding
identities. An input or digest mismatch prints the first differing
paths and checksums to stderr and stops the replay.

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
  "$probe/observers.txt" "$out" > "$out.coverage.tsv" 2> "$out.diagnostics"
rg --no-filename '^c6-detail[[:space:]]' "$out"/*.trace | sort -u > "$out.digest-details.tsv"
```

The filtered lines contain the first differing digest-stream offset,
unit classes, substitution section if known, neighbouring references,
and references unique to an image. The presence of a reference in one
stream alone does not prove a changed selected callee. Match the trace
to the original report, the edit, and the binding evidence for the site.
Keep the diagnostics local. Publish the filtered lines and coverage TSV.
