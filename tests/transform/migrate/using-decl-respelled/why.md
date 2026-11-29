09 §7 U2: an owned using-declaration naming only movers (`using legacy::Mine;`)
is respelled by R3 to `using acme::Mine;`, and uses found through it in the same
scope stay unqualified.
Pre-image: owned `legacy::Mine == 6`; `namespace user { using legacy::Mine; ... }`.
Post-image: `using acme::Mine;`, use `Mine` kept. Wrong edit: keeping
`using legacy::Mine;` fails to compile.
