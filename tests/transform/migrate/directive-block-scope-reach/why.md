09 §7 U1 (ii): for a using-directive at block scope, U1 scans only tokens
after `q` inside that block (its whole reach); an identifier declared in `acme`
used in a later function outside the block does not block pairing or get captured.
Pre-image: global `x == 1`, read-only `acme::x == 2` and `legacy::dep == 10`;
owned `legacy::mine == 20`; block-scope `using namespace legacy;` in `f()`, while
later `g()` reads global `x`.
Post-image: `using namespace acme;` is paired inside `f()`, and `g()` keeps `x`
unqualified (`== 1`). Wrong edit: scanning past the block marks `f()` unpaired.
