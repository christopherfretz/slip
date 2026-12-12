# Group 10: a retargeted directive whose nominee keeps a part

Rule: `--from legacy --to acme`, policy `stay legacy::k()`.

`legacy` has a moving opening (`f`) and, below the directive, a staying one
(`k`). The directive reaches only `f`, so the plan retargets it
(`using namespace acme;`), but in Kiln's split the nominee `legacy` keeps its
`Retained` part, so the written directive does not follow the rename.

Seen (frozen head): `legacy::f` refused `projection_directive_edit` (the Slip
pre-refusal of group 9).

Expected, and seen once Slip passes the retarget as no input: Kiln answers in
its own projection. The relative `acme::f` is not certified (its lookup goes
through the directive, which nominates the retained part); the rooted
`::acme::f()` is certified (a rooted lookup does not use the global
namespace's directives once `acme` is found). The run is `refusal_free` in one
round. A lookup through the directive that Kiln refuses here is WP-5160's.
