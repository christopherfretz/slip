# WP-218 lookup refusal replay

This probe replays the Map workers that emitted `spell_rejected: admit_image_lookup_failed` on candidate first-adopted final S6 pin sites. It prints the typed Kiln error where the namespace image admission fails, plus the written-reference route records. Map outcomes, inputs, edits and pins must match their original shards. Each replay uses a reserved Map round, so supply a scratch copy of the kept run and use the original `KILN_RESOURCE_DIR` and compilation inputs.

Run from the probe worktree with its pinned Kiln initialized and a fresh or probe-specific `CARGO_TARGET_DIR`.

```sh
KILN_RESOURCE_DIR=/original/resource \
CARGO_TARGET_DIR=/scratch/wp218-target \
  bash evidence/218-pin-census/replay.sh /scratch/kept-run-copy /scratch/wp218-out 6
```

Publish `key-sites.tsv`, `site-coverage.tsv`, `replay.tsv` and the per-round `*.trace` and `*.judge` files. The candidate join includes raw notes at sites that may have been deferred by the judge. The first-adopted pure counts in `summary.json` remain the census denominator.

Trace columns in order are `wp218`, path, start byte, end byte, typed error, softened lookup category, culprit declaration and location, probed namespace path, reference role, tier, flags, extra flags, qualifier count, operator and routes.
