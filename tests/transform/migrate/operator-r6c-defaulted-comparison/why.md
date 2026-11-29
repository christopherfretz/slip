09 §4 S4, §5.1 M4, §6.2 R6c, R4: a defaulted comparison (`operator== = default`)
implicitly compares each member by ADL; S4 keeps `legacy::operator==(Dep, Dep)`
with read-only `legacy::Dep`, so R6c keeps the defaulted comparison on `Wrap`.
Pre-image: read-only `legacy::Dep`; owned `legacy::operator==(Dep, Dep)`,
`legacy::Wrap` with defaulted `operator==`, and global `GW` holding `legacy::Dep`.
Post-image: `operator==` stays in `legacy` (S4+M4); `Wrap` moves to `acme` with
`legacy::Dep d` (R4) and `= default` kept (R6c); global `GW` stays untouched.
Wrong edit: moving `operator==` to `acme` fails to compile `GW{{2}} == GW{{2}}`.
