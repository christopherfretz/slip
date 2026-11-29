09 §4 S5, §5.1 M4, §20 (WP-178 ruling 4): an owned function template with the
same entity key as one already declared in `acme` collides (`collides`) and stays
in `legacy`, while non-colliding siblings move to `acme`.
Pre-image: read-only `acme::pick(const T&) == 100`; owned `legacy::pick(const
T&) == 1` and `legacy::other() == 5`.
Post-image: `pick` stays in `legacy` (M4), `other()` moves to `acme`.
Wrong edit: moving `pick` to `acme` fails to compile (redefinition).
