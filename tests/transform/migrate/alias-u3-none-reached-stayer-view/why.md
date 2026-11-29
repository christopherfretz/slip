09 §7 U3, §5.1 M1, §6.2 R3: when no entity is reached through an owned
namespace alias `L` and its target namespace (`legacy::sub`) has a stayer's view
in some observer of the file, U3 keeps `L` on the stayers' view (`legacy::sub`).
Pre-image: read-only `legacy::sub::dep == 1`; owned `legacy::sub::mine == 2`;
unused `namespace L = legacy::sub;`.
Post-image: `mine` moves to `acme::sub::mine` (M1, R3), while `namespace L =
legacy::sub;` is kept untouched. Wrong edit: retargeting `L` to `acme::sub`.
