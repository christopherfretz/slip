09 §4 S5, §5.1 M4, §20 (WP-178 ruling 4): S5 matches functions by key against
functions and by name against non-functions; owned `legacy::f(int)` collides with
read-only object `acme::f`, so `f(int)` stays in `legacy` while `other()` moves.
Pre-image: read-only `acme::f == 10`; owned `legacy::f(int)` and `legacy::other()`.
Post-image: `f(int)` stays in `legacy` (M4), `other()` moves to `acme`.
Wrong edit: moving `f(int)` to `acme` fails to compile (redefinition as different kind).
