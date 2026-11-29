09 §7 U3: when all entities reached through a namespace alias stay, U3 keeps
the alias on the stayers' view (`legacy::sub`) and uses through `L::` stay kept.
Pre-image: read-only `legacy::sub::Dep == 3` reached through `L = legacy::sub`;
owned `legacy::other == 4` moves elsewhere.
Post-image: `namespace L = legacy::sub;` and `L::Dep` are untouched, while
`legacy::other` moves to `acme::other`. Wrong edit: retargeting `L` to `acme::sub`
fails to compile.
