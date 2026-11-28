03 §7 hazard 10, 09 §6.2 R7, §7 U4: an unqualified friend redeclaration
and an elaborated type specifier (`struct DepFriend *`) in a moved class must both
be qualified to `legacy::DepFriend` rather than declaring `acme::DepFriend`.
Pre-image: read-only `legacy::DepFriend`; owned `legacy::Host` with
`friend struct DepFriend;` and `check(struct DepFriend *)`.
Post-image: both become `legacy::DepFriend` (U4 and R7/R4). Wrong edit: keeping
unqualified `DepFriend` fails access check and type match.
