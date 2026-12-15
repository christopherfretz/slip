# Selected mover keys for Kiln -1819

Build this probe at its recorded Kiln pin.

```sh
cargo build --locked -p slip_cli --bin export_moved_keys
python3 evidence/228-moved-kiln-keys/export.py \
  target/debug/export_moved_keys "$keep" "$plan_id" \
  "$llvm_project_source_root" "$original_kiln_resource" "$out.jsonl" -j 6
```

The keep must have its final `summary.json`, `declared.decl` and
`verify-store/plans/<plan-id>.plan`. The exporter reads the original compile
inputs in place and leaves the keep untouched. The source root sets the
relative main-file label in every row. Use the LLVM project checkout root
for SupportTests because it includes third-party test sources.

Each row has `main`, the plan's ObserverId as `command_id`, and a sorted
`moved_keys` set. Each key is the original bytes from
`decl_identity_key(ast, sm, d, None)`, in lowercase hex. Match the final
fold's `summary.sides.movers` against the same Slip unit IDs in each
ordinary pre-image parse. A DECL rule or a changed linker name alone does
not put an entity into the set. The export includes empty sets to preserve
the observer roster.

Keep the companion coverage JSON. It lists units the probe could not match
and matched units for which Kiln returned no key. It also records pre-image
parse status and the comparison with the retained Verify Map inputs where
available. Treat rows from different inputs as provisional. Hex keys are
opaque, and comparisons must use the corresponding Kiln identity encoder.

For output `moved-keys-slice.jsonl` the probe also writes
`unkeyable-slice.jsonl` beside it, one row per observed unkeyable mover.
Each row records the observer, Slip unit ID, relative declaration file,
zero-based byte range of the name (or the declarator for an unnamed
declaration), written and identity declaration kinds, and linkage.
Locations in macros use the expansion position. `hi` is null if both
endpoints do not give a nonempty range in one file. `file` is null if
there is no usable path under the source root. `internal_linkage` records
the identity encoder's explicit condition. Other failures retain
`kiln_decl_identity_unavailable` because the encoder returns an Option.

For a producer comparison, pass `--compare-kiln` with the original
retained PLAN, source root and resource directory. This allows a different
exporter Kiln build and records both versions in coverage. Compare the same
observer roster and require matching pre-image inputs and no unmatched
mover units. Check that each observer retains every previous key and
inspect the new unkeyable rows for any remaining producer gaps.
