# SupportTests macro pin replay

Use the complete kept -206 head run. Its published summary is in
`probes/206h-support-store` at `78c843eae`. The run used Slip `97e6585c7`,
Kiln `6c57c29bc`, plan
`198d6970f13630729bb6c55ba3581b60d96a314abc7891fd39400e6d2d9e8876`,
and transform
`760be03d7d69dc8829b64c830992f0d510d07d2d75f11fda5532141fedd2a0fd.trfm`.
The final round is 6 and the recorded mover set has 1,602 keys.

From the probe checkout, with its pinned Rust toolchain on PATH:

```sh
CARGO_TARGET_DIR=/scratch/wp219-target \
  bash evidence/219-macro-pins/run.sh /original/kept-run /scratch/wp219-out
```

Keep the original `summary.json`, `migrate-store/basis.*`,
`migrate-store/{plans,transforms,blobs,edits,shards}`, and
`migrate-store/{pins-explain.*,frozen-explain.*}`. The public archive
omits blobs and shards. The replay opens the original store read-only,
uses the recorded survey and fallback each round, checks the basis
digests, and checks the exact final mover set. It does not parse any
source files and does not need the original resource directory.

The output `release.tsv` includes exact first-adopted key membership
for both fold block refusals and effective `macro_body` Map refusals,
site witnesses by key, mutually exclusive sets of causes, and any
other recorded refusal class that also pins the key. Each `result`
gives group, pins removed, movers after removal, new movers, lost
movers, direct releases and downstream releases. `all_exclusive_macro`
preserves a key with any retained non-macro refusal class. The
remaining variants remove the whole named group and retain all other
final pins. Removing pins refolds the recorded facts. It cannot
predict a fresh plan's new pins, source edits, or Verify results.

The local synthetic fixture with an owned object-like macro writing an
entire namespace and declaration reproduced the baseline and released
its only function when its `rename_projection` pin was removed.

## Typed macro shapes

After the release replay, run this from the same checkout against the same
kept store. Use the original resource directory and compile inputs, including
the original paths in the stored plan. The shape probe checks each reparsed
observer's outcome and full input digests against the original survey shard.

```sh
KILN_RESOURCE_DIR=/original/resource \
CARGO_TARGET_DIR=/scratch/wp219-target \
  bash evidence/219-macro-pins/shapes.sh /original/kept-run /scratch/wp219-out
```

Publish `release.tsv`, `shapes.tsv`, `partition.tsv`,
`shape-groups.tsv`, and `shape-release.tsv`. The probe reports observer
coverage at each reduced claim. At block-only spans it inspects one original
observer for each distinct survey members fact with that span, and reports
any missing matches. It joins Kiln's invocation and definition records,
parameter uses, conditional-arm records, and declaration extents. No text
matching supplies a macro form, ownership, or token origin.

The shape grouping preserves the full combined refusal causes for each key
and distinguishes available versus partial evidence. Shaped groups remove
all their keys in the final refold. A definition's paste/stringize flag
records an operation, while `made` on a declarator records its actual
Kiln token origin. Include guards are reported separately from other
conditionals. Supplying the original store and the exact release output
makes this probe reproducible without writing into the kept store.

The `map_cause` rows join original raw Map claim notes to the key in
that reader's pin entry. `unnoted` denotes a refusal without a
producer subcause note, such as a transported block refusal.
`map_key_not_from_reader` covers a reduced site where that reader
refused but supplied a different key.
