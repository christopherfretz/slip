09 §6.2 R2(c): a name found through a using-directive `U` is kept when `E`
remains a member of a namespace nominated by `U` post-image (and is not captured).
Pre-image: read-only `legacy::dep == 5` (stays), owned `legacy::mine == 2`
(moves); global `using namespace legacy;` reaches only `dep` in `g()`, while
`legacy::mine` is qualified directly.
Post-image: `using namespace legacy;` is untouched, `dep` in `g()` is kept by
R2(c), and `legacy::mine` moves to `acme::mine`. Wrong edit: removing `dep`'s
directive or qualifying `dep` as `acme::dep` fails to compile.
