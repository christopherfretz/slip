WP-394 (design breadth plan §4.2): the survey readers of the rule under a
nested `--from outer::legacy --to outer::acme`. The identifier the run renames
is the last component of `--from` (`legacy`); the parent `outer` is never
respelled.

- §5 macro audit: `LEG_F` (body `legacy::f()`) is edited and `LEG_CALL`
  (`legacy::fn()`) is crossing; `OUT_KEEP` and `OUT_CALL` name only `outer`
  and are neither. Read from the root, both `OUT_` macros were listed.
  `LEG_UNUSED` is never expanded, so only its body's `legacy` lists it: a
  pre-check reading the root skipped it.
- §6 generated: `rel.inc` writes `legacy::y()` (the renamed component first)
  and `rooted.inc` writes `outer::legacy::z()` (the root first); both name the
  renamed namespace inside the block that includes them, so both are
  `requalify`. Read from the root alone, `rel.inc` was a `fragment`.
- §7 uncovered: the skipped group spelling `legacy::f()` affects `legacy`; the
  one spelling `outer::keep()` affects nothing. Read from the root, the first
  lost `legacy` and the second gained `outer`.
- §8 strings: `"legacy::Widget"` and `"outer::legacy::Widget"` spell `--from`;
  `"outer::keep"` does not. Read from the root, `"legacy::Widget"` was missed
  and `"outer::keep"` was a hit.
