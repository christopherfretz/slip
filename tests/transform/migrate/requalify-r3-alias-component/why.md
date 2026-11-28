09 §6.2 R3, §7 U3: a namespace-alias component is kept iff the alias denotes
the namespace on `home(E)`'s path post-image; otherwise R3 replaces the alias
component with `home(E)`'s full path.
Pre-image: `namespace L = legacy::sub;` reaches both stayer `Dep == 1` and mover
`Mine == 2`, so `L` remains on the stayers' view `legacy::sub`.
Post-image: `L::Dep` is kept (R2(a)), while `L::Mine` becomes `acme::sub::Mine`
(R3 replaces `L`). Wrong edit: keeping `L::Mine` fails to compile.
