09 §4 S5, §5.1 M4, §20 (WP-178 ruling 4): S5 counts every name a unit declares
in its namespace, including hidden friends, and matches functions by name against
non-functions; `legacy::C`'s hidden friend `describe` collides with read-only
object `acme::describe`, so `C` stays in `legacy` while `other()` moves.
Pre-image: read-only object `acme::describe`; owned `legacy::C` (hidden friend
`describe`) and `legacy::other()`.
Post-image: `C` stays in `legacy` (M4), `other()` moves to `acme`.
Wrong edit: moving `C` into `acme` fails to compile (redefinition as different kind).
