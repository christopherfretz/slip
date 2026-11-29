09 §6.2 R6b: a member operator (`how = Member`) with no greedy arrival in
`opcapture(F)` is kept untouched when its owning class moves.
Pre-image: owned `legacy::Num` with member `operator+`; global expression
`legacy::Num{2} + legacy::Num{3}`.
Post-image: `Num` moves to `acme::Num`, and `a + b` stays unchanged.
Wrong edit: refusing a member operator as `operator_split`.
