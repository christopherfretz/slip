09 §4 S5, §5.1 M4: an owned function with the same signature as an existing
function in `acme` collides and stays in `legacy` (wrapped by M4), while
non-colliding siblings move to `acme`.
Pre-image: read-only `acme::compute(int) == x + 100`; owned `legacy::compute(int)
== x + 1` and `legacy::other() == 5`.
Post-image: `compute(int)` stays in `legacy` (M4), `other()` moves to `acme`.
Wrong edit: moving `compute(int)` to `acme` fails to compile (redefinition).
