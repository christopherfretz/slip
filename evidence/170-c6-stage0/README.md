# C-6 design replay on the retained slice

Use the migration and Verify stores from the judged slice at Slip
`4970f1bd7`, Kiln `fdcf66c97` (kept run `llvm-mason-361641-…`). Check out
this probe at that Kiln pin. Keep the original corpus at its recorded
location. Use the recorded `KILN_RESOURCE_DIR` from the Verify replay
(`/Volumes/AgentWork/slip-helper/slip/.worktrees/m170/kiln/resource`).
A copied store is fine. The scan requires exact input path, size and
content records in all 151 original surveys, and exact kind-35 bytes
after reparsing each observer. It also checks the final DECL identity.

```sh
evidence/170-c6-stage0/run.sh \
  "$kept/migrate-store" "$kept"/verify-store/declared/866ec7de*.decl "$out"
```

The fold first reproduces the candidate's original basis, 1,746 movers
and 1,091 stayers. It checks that the site census projects to every
kind-35 pair before running the variants. The same final 486 pins, policy,
observers and directives apply to all variants. V0 is ordinary ties
restored on that fixed basis. The independently migrated control moved
1,089/2,837 with a different pin history. The final fields of each
`result` row are movers, stayers, newly moving vs V0, lost vs V0 and
the number of surviving file/pair ties. None measure a verified image.

- V1 keeps K1–K6 and every site without a selection witness.
- V2 also releases eligible unwitnessed operator sites.
- V3 also releases eligible unwitnessed named sites, including the K6
  proxy. This is an upper bound.
- V4 uses V2 and waives K1. Other keep classes still apply.
- Each `only-K*` run holds one keep class on the V3 baseline.

K1 reports Kiln's coverage gap class and a separate route-join gap.
K2 uses the actual DIGS set-site admission code on the pre-image, with
the recorded namespace rules enabled. It separately counts static
assertions, unowned text, content-keyed units and sites with no admitted
set. This answers what the pre-image can represent. It does not prove
that a corresponding post-image will admit the same comparison. K3
distinguishes ordinary from Both selections. K4 uses the typed
using-shadow and its original declaration. K5 counts written template
arguments as a conservative proxy until WP-5243. K6 counts named sites
with no selection in any reader as a proxy until the typed ADL-reach
record exists. Witnesses are joined across observers by written site
and role, including readers that emit no kind-35 pair at that site.

Use `census-summary.tsv` for aggregate counts. The `observer` rows in
`fold.tsv` give the observer rollup. Classes in the folded site totals
overlap when different candidates or observers at a site have different
reasons. `components.tsv` traces the largest S6 component and the
largest strongly connected component using the fold's observed
propagation in V1 and V2. Its provenance paths use the real stay
witnesses and list the retained S6 sites along those paths. ADL witnesses
show what the fold used and do not make arbitrary subsets of an ADL
route into sufficient reasons to stay.

The raw scan and logs can carry local paths. Keep them on the hub.
The aggregate summary and observer rows omit paths. Review the component
rows for local source spellings before publishing them.

Local check: both runners compile with warnings denied. An independent
one-observer closed-world fixture replays the original kind-35 facts and
basis, moves 3/5 under the prototype and V1–V4, and moves 1/5 with all
ordinary ties restored. The component trace follows the surviving ADL
edge to the original policy seed.
