# Inspect four final R2 directive decisions

This probe adds only evidence files to Slip 1a7d394df with Kiln bc441d23d.
Use a clean disposable checkout. Set CARGO_TARGET_DIR to a fresh absolute
target for the probe and KILN_RESOURCE_DIR to R2's resource directory.
Run sequentially from the checkout root. The first argument is either the
kept directory holding summary.json and migrate-store or migrate-store
itself. Each output directory must be new.

```sh
bash evidence/225-four-directives/run.sh "$SLICE_KEEP" "$PWD/slice-out"
bash evidence/225-four-directives/run.sh "$SUPPORT_KEEP" "$PWD/support-out"
```

Publish only replay.tsv and traces.tsv from each output. Keep scratch,
the raw traces and any error logs local. Expect one checked row for
1038914 (round 4) and three for 981471 (round 8).

The driver copies the final basis, its referenced parts, ownership list,
transform and plan into fresh scratch storage. It issues one Map job per
reader without changing the original store. Every replay must match the
original input set, edits and pins. The script removes diagnostic logging
from the disposable checkout on exit. The patch adds no new queries.

Use the observer name and pre-image byte offset to find each directive.
The declaration ID joins basis, image and unpair rows within a reader.
A missing basis entry means Keep. The image distinguishes a withheld pair
from demotion or a plan fallback. An unpair row shows the retained
declarator's span, wrapped state, session result and route IDs. A rebuilt
row marks the separate WP-379 path. Member rows give the unrooted
declarator result even when session construction succeeded.
