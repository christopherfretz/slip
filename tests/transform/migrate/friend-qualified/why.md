09 §7 U4, §6.2 R3: qualified friend declarations (`friend struct legacy::Ally;`
and `friend constexpr int legacy::peek(Host);`) are respelled by R3 when the
befriended entities move to `acme`.
Pre-image: owned `legacy::Ally` and `legacy::peek` befriended by global `Host` to
read private `secret == 7`.
Post-image: both friend declarations become `acme::`. Wrong edit: leaving
`legacy::` causes private-member access errors in `acme::Ally` and `acme::peek`.
