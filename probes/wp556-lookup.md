# WP-556 reader lookup probe

Run from this tree with its pinned Kiln checkout. Use the original job 50
environment and source tree. STORE denotes the retained migrate-store itself.
No new compilation database is needed. This reads one map.1 command and its
inputs and reruns the pre-image front end. It never runs the planner or judge.

```sh
cargo build --release -p slip_cli --example wp556_lookup
reader=0b980e69ba9d9ca922c62c008afdf0069da9d86dfd3df29a4a93f601511cd7cb
"${CARGO_TARGET_DIR:-target}/release/examples/wp556_lookup" "$STORE" "$reader" probes/wp556-job50.tsv > lookup.tsv
```

Check for exit 0 and stderr containing paths_and_digests=ok. Return lookup.tsv
and that line. The probe requires the retained observer ID to agree with its
normalized command, the named plan to agree with its encoded content, and
the entire sorted replay input list (paths, sizes, digests) to match map.1.
File suffixes in the query must each select exactly one recorded input.
Resolve-skipped-includes follows the placement-hazards.1 marker. No placement
policy, transformations, or relocation facts are reconstructed.

Numeric IDs are 1-based row numbers in the supplied 426-row job 50 unlocated
diagnostic extract. Queries use Caret start offsets. Suffixed IDs independently
query a Subject or Range start (suffix number is the evidence array position).
The 424 generated carets are unchanged, as the include has no OVLY entry.
The two Function.cpp post carets 33061 and 32895 reverse to pre 31571 and
31405 in unchanged spans. Messages play no role in the lookup.

TSV fields start with ID, association, file instance, pre lo and pre hi.
A query row shows the actual path and input context. An at row is a Kiln
written-reference spelling range [lo,hi) containing the queried byte or
a tokenless construct anchored at that byte. A decl_anchor row is a
declaration location, not a lookup. A near row (12 bytes for written
references, 24 for tokenless anchors) is context only. The probe records
entry, specialization, substitution and tokenless results separately.
The lookup state, selected routes, full keys or key errors, declaration
locations, and using-directive paths are in the remaining fields.
Tokenless selections have no route_selected API and use selected=None.
When found is empty on a resolved reference the entity itself was found.
A missing row does not establish a missing lookup in the language. These
are recorded spelling references, not a replay of point-of-use lookup.
Macro expansion-only coordinates and noncontiguous spellings are outside
this probe. No association is inferred from a nearby location.
