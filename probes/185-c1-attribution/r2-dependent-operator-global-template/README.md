# r2: a dependent operator in a global-scope template, found through `using namespace legacy;`

Rule `legacy acme`, empty policy.

`fits<T>` is a static function template at global scope (holder: not a unit, so it
never moves). Its `N == static_cast<unsigned>(N)` is a dependent operator. The
definition-time ordinary lookup finds `legacy::operator==` through the global
`using namespace legacy;`.

Seen (Slip 1aeb73910, Kiln d57459ef4): `legacy::operator==` stays with
`S6 ordinary_lookup via=0 at=a.cpp@96` (the `==`), while `legacy::Big` moves. The
operator is left behind its class (`adl_reach_lost`). The run is accepted, so this costs
movers, not correctness.

Why: `collect_ordinary_definition` (crates/slip_refactor/src/relocate/holds.rs) drops a
route's directive when it resolves to the holder's own unit ("a directive in the
holder's or the candidate's own text adds no endpoint"). The global directive and the
global holder are both fixed, so the route is written as a plain kind-35 pair
(holder Fixed, found Keyed). fold.rs then seeds the found function to stay
(`ordinary_seeds`). The plan pairs that directive (`using namespace acme;` beside it),
so after the move the definition-time lookup still finds `acme::operator==`.

Expected: `operator==` moves with `Big`. The route through a directive that the plan
pairs is not a reason to stay. Whether the found set survives the projection is a
question for Kiln's session, not a Slip seed.

Lib/Support: `NativeFormatting.cpp` `write_unsigned` / `write_signed`
(`N == static_cast<uint32_t>(N)`, `N >= 0`, `-(UnsignedT)N`) through
`using namespace llvm;`. Every `llvm::operator==`, `operator>=` and `operator-` is
seeded to stay, and so is their closure (APInt, APSInt, ArrayRef, DenseMapInfo, ...):
695 stayers rooted there in the last round, 0 Slip refusals.
