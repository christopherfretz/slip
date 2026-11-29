03 §7 hazard 9, 09 §4 S5, §6.2 R5 (c1), R4: pre-existing `acme::Clash`
pins colliding `legacy::Clash` in `legacy` (S5), and `acme::helper` captures
unqualified global `helper()` inside moving `legacy::g()` (R5 + R4 -> `::helper()`).
Pre-image: read-only `acme::Clash` and `acme::helper() == 2`; global `helper() == 1`;
owned `legacy::Clash` and `legacy::g()` returning `helper()`.
Post-image: `Clash` stays in `legacy` (M4), `g()` moves to `acme` with `::helper()`.
Wrong edit: leaving `helper()` unqualified fails `static_assert(acme::g() == 1)`.
