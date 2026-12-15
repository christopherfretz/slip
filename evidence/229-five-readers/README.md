# Five-reader lookup probe

Use a clean probe worktree with the pinned Kiln, the original #266 R2
resources, and the original 981471 run. A fresh debug target keeps the
three rlibs unambiguous. The runner applies temporary tracing during
the build and reverses the patch on exit. It reads the retained store
and publishes the replay blobs, shards and logs under the new output.

```sh
KILN_RESOURCE_DIR=/original/resource CARGO_TARGET_DIR=/scratch/target229 \
  bash evidence/229-five-readers/run.sh /original/keep /scratch/new-output
```

Return replay.tsv and traces.tsv. No scratch shards, judge or raw logs
are needed. Round 1 must reproduce the five recorded readers' inputs,
edits and pins. Both control folds must reproduce their stored basis
IDs. Round 2 of this probe subtracts only the 12 YAML roots from
the original 365 pins and maps the same five readers using that fold.
The worker records exact physical opening anchors, session gates,
split lookup results and nominal results. A projected move in the fold
is provisional until the corresponding readers agree on an edit.
No product decision uses this probe.
