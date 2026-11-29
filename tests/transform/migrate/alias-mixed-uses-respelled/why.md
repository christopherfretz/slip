09 §7 U3, §6.2 R3: when entities reached through a namespace alias span both
sides, U3 keeps the alias on the stayers' view (`legacy::sub`) and R3 respells
every use of a mover through the alias to its full path (`acme::sub::Mine`).
Pre-image: read-only `legacy::sub::Dep == 1` and owned `legacy::sub::Mine == 2`,
both accessed via `namespace L = legacy::sub;`.
Post-image: `L` stays `legacy::sub`, `L::Dep` kept, `L::Mine` becomes
`acme::sub::Mine`. Wrong edit: retargeting `L` to `acme::sub` breaks `L::Dep`.
