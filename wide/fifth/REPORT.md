all of clang, twenty names renamed, 7 hand edits, unreviewed cures `work/wp-1105-qualified-name-in-a-macro-body`, `work/wp-1107-directive-decided-by-its-own-readers`, `work/wp-1106-dependent-qualified-call-without-a-movement`, `work/wp-1104-unplaced-row-under-the-digest`, 1,242 units, 64 CPUs, tool main e32498b47e93 + C2 79a20e281c68 + C1 f8059c6fd4eb + C3 adc416fb67d5 + C4 a0cda2d4e982 (front end b8bfcb5d3db7), one judgment: judgment y at minute 109.1 (began 79.2); ended by itself y (exit 1, stop conflicts); list y: 6,723 items, 1,163 roots, conflicts 0, gaps 6,723 (spelling 6,723, proof 0); readers accepted 500, refused 0, image not parsed 742; parsing units with an equal digest 500 of 500; stayers 1 of 14,495; workers 34; peaks 12.6 GiB (top process) / 55.7 GiB (all processes, sampled)

**FIRST VERSION, counts alone.** Every figure is from one run with unreviewed cures: WP-1104, WP-1105, WP-1106, WP-1107.

What is behind the five first errors: **624 of the 742 images still fail at a kept `using namespace clang;`** (C1, 660 of 928 directives are kept), 116 at a new place of the kind of C2 (`ASTMatchersMacros.h:410`), 2 at something else. C3, C4 and C5 block no image and no reader. No conflict is left.

| | Fourth pass | This pass |
|---|---|---|
| Readers accepted | 165 | 500 |
| Readers refused, image parses | 23 | 0 |
| Images that do not parse | 1,054 | 742 |
| Parsing units with an equal digest | 187 of 188 | 500 of 500 |
| Items / roots | 7,678 / 1,357 | 6,723 / 1,163 |
| Conflicts | 2 | 0 |
| `using namespace clang;` kept | 917 of 928 | 660 of 928 |
| `place_read_two_ways` | 557 | 557 |

The tables are in `analysis/`. The full report follows on this branch.
