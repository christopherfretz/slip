# Group 9: a retargeted directive whose nominee is renamed whole

Rule: `--from legacy --to acme`, everything owned, empty policy.

Every member of `legacy` (and `legacy::sys`) moves, so the plan retargets both
directives (`UdirEdit::Retarget`): `using namespace acme;`,
`using namespace acme::sys;`. The qualified use `legacy::f()` is the one
spelling question.

Seen (Slip at the frozen WP-405 head, Kiln a3e1ff69e): `legacy::f`
refused `projection_directive_edit`: Slip refused the whole unit's projection
because the after-image held a directive edit other than a pair. That is a
Slip pre-refusal: since WP-5136 Kiln's split reads a written directive whose
nominee it renames as nominating the renamed namespace, so the retarget needs
no input.

Expected (and seen once Slip passes the retarget as no input): `acme::f()`
certified, the run `refusal_free` in one round.

Lib/Support shape: `using namespace llvm;` in every `.cpp`.
