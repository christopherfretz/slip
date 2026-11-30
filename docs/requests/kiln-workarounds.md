# Kiln workarounds in Slip (ledger)

Kiln's implementation is frozen until Thursday 2026-12-03. On 2026-11-30 at 08:31 ET the operator ruled:
- A tiny workaround for a Kiln defect may go into Slip, but only if it is recorded here.
- Anything that would mean redesigning an implementation is not worked around. Report it to kiln-helper as critical, with a minimal reproduction.

When Kiln resumes, hand this ledger to kiln-helper. Remove each workaround once the fix is at Slip's pin, and delete its row.

| # | Kiln defect (Kiln WP, if any) | Reproduction | Slip location | How to remove | Added (WP, date) |
|---|---|---|---|---|---|
| 1 | No source location for the punctuation that bounds four kinds of node (a request, not a defect; full text in `docs/wp/WP-185.md`, fix round 6, "For Kiln"): a function declarator's parameter-clause `(` `)`, a call's or construction's opening `(`/`{`, a member or base initialiser's closing `)`/`}`, a `goto`'s label and `;` | `int f(int a);` (`(`, `)`); `g(1)` and `S{1}` (the opening bracket); `D() : m(v + 1) {}` (the `)` after `v + 1`); `goto out;` (`out`, `;`) | `crates/slip_digest/src/tree/extents.rs`: `scan_param_parens` and its `ends_with(')')` test, `find_next_punct`, `scan_balanced_delim`, `scan_to_semicolon_after` (second readers; their extents are marked `scanned` and never bound a hole, `spec/digest.md` §15.5 rule (g)) | Read the recorded Locs, delete the four scanners and the `scanned` marks they set | WP-185 FR6, 2026-11-30 |
