# Group 12: a guarded pair's added directive (DirectiveNomination)

Rule: `--from legacy --to acme`. `src/dep/` is read-only; empty policy.

`using namespace sys;` (through `using namespace legacy;`) reaches the stayer
`legacy::sys::stays_sys` and the mover `moving_sys`, declared below it, so the
plan pairs it with a guard (WP-351 `PairGuarded`): Slip writes

    using namespace sys; namespace acme { namespace sys { } } using namespace ::acme::sys;

and passes `using namespace ::acme::sys;` as an `AddedUsingDirective`
(`rooted`, `target` `acme::sys`). The guard is not part of that input.

Seen (Kiln a3e1ff69e): `RequalSession::with_retained_openings` refuses
`DirectiveNomination` (the projection has no `acme::sys` at the insertion
point: it is declared further down), so every spelling of the unit refuses
(`kiln_directive_nomination@with_retained_openings:refused`), here the nominee
`sys` (a.cpp+57..60). Round 2 pins `moving_sys`.

Request: an input for the guard (an added empty namespace definition before
the added directive), or say what the client must pass so the added directive
nominates a namespace the projection declares later in the unit.

Lib/Support: the round-2 `kiln_directive_nomination` sites.
