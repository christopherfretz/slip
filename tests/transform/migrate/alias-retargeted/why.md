09 §7 U3: when all entities reached through a namespace alias move, U3
retargets the alias to the movers' view (`acme::sub`) and uses through `L::` stay
kept by R2(a)/R3.
Pre-image: owned `legacy::sub::Mine == 8`; global `namespace L = legacy::sub;`
and `L::Mine`.
Post-image: `namespace L = acme::sub;` and `L::Mine` kept. Wrong edit: leaving
`namespace L = legacy::sub;` fails to compile.
