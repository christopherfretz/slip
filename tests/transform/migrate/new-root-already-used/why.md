09 §2 (resident), §4 S5, §5.1 M4, §6.2 R5/R11/R4, §17.4 (`M4-R1b`): migrating
into a destination `acme` already populated by both read-only dependency code and
an owned resident exercises S5 collision, R5 capture, and R11 arrival together.
Pre-image: read-only `acme::helper() == 20`, `acme::clash(int) == x + 100`;
global `helper() == 1`, `shared_val() == 10`; owned `legacy` + resident `acme`.
Post-image: `clash` stays in `legacy` (S5, M4); `moved()` qualifies `::helper()`
(R5+R4); resident `acme::resident()` qualifies `::shared_val()` (R11+R4).
Wrong edit: moving `clash` collides; omitting `::` fails `static_assert`.
