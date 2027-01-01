all of clang, twenty names renamed, 10 hand edits, unreviewed cures `work/wp-1114-directive-unknown-entity` at c01b660e760e and `work/wp-1113-macro-body-name-used-inside` at 268d29292c21, 1,242 units, 64 CPUs, tool main 82e1d18d8a1e (front end 4e74e6cc8194), one judgment: judgment n (began 76.2, stopped in it at minute 125.1 with 938 of 1,242 readers judged); ended by itself n (exit 143, stop: the script's limit of 125 minutes); published n; list n: no items, no roots, conflicts, gaps and steps not known; readers accepted not known (no list), refused not known, image not parsed 16, no verdict 304; parsing units with an equal digest 917 of 922, the other 5 equal in the core; stayers 1 of the owned entities; workers 26; peaks 11.9 GiB (top process) / 52.7 GiB (all)

FIRST VERSION: the counts alone. They are read from the verdict that the store holds for each judged reader.

| | Fifth pass | This pass |
|---|---|---|
| Readers judged | 1,242 | 938 |
| Images that parse | 500 | 922 |
| Images that do not parse | 742 | 16 |
| No verdict | 0 | 304 (not judged when the run was stopped) |
| `using namespace clang;` kept | 660 of 928 | 10 of 928 |

The first errors of the 16: a kept `using namespace clang;` 12 (5 of them in `lib/AST/ExprConstShared.h:24`, 7 in tests of `unittests/Analysis/FlowSensitive`), `Value` is ambiguous 2, no matching `toString` 1, `deref` is ambiguous 1.

The hand edits: `HAND-EDITS.md`. The trial: `trial/README.md`.
