09 §6.2 R3, R2(a): a qualified name is respelled by its referent's post-image
home, not by the namespace name alone, so two views of `legacy::x` diverge.
Pre-image: read-only `legacy::x::Dep == 1` (stays) and owned `legacy::x::Mine == 2`
(moves); global `g()` writes `legacy::x::Dep + legacy::x::Mine`.
Post-image: `legacy::x::Dep` is kept (R2(a)) while `legacy::x::Mine` becomes
`acme::x::Mine` (R3). Wrong edit: rewriting both to `acme::x::` fails to compile.
