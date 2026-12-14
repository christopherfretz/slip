# D-2a Step 0 fold census

Run this read-only replay on the retained D-1 slice and SupportTests stores
from Slip `d62df7c1d`, Kiln `1a397ef62`. The design used slice run
`llvm-mason-429712-…` (1,416/2,837) and SupportTests run
`llvm-mason-450830-…` (1,408/3,889). Use the final basis from each run.
The replay checks that the untouched fold reproduces that exact basis
before testing any cut. It needs the original round-zero survey shards
and their fact blobs. It never opens a C++ file or calls Kiln.

```sh
store="$kept/migrate-store"
plan=$(jq -r .plan "$kept/summary.json")
round=$(jq -r .rounds_run "$kept/summary.json")
# Use the run's migration transform, rather than a Verify record.
evidence/208-d2a-stage0/run.sh "$store" "$plan" "$round" \
    "$store/transforms/<transform>.trfm" "$out"
```

The replay reuses the C-6 probe's retained survey and fold approach.
It substitutes content-addressed facts in memory so the same reducer handles
S1–S8, policy, wrapping and placement. The surveys, pins, and directive
fallbacks come from the retained run.

- B1 cuts kind-35 rows whose candidates have a typed named-namespace
  function or function-template designator. Existing using-declarations,
  unnamed namespaces, specializations, members and missing designators
  keep their ties.
- B2 also allows a bridge for a kind-7 ordinary or ADL route, except
  `h_reach`. B3 includes `h_reach`. A hold disjoins its routes, so one
  eligible route makes it a candidate for this upper bound. A request is
  counted only if every original route is dead after the fold. The replay
  keeps the fold's existing exception for a potential `h_reach` whose
  functions all stay.
- A-lead counts a written lookup inside its staying holder's W1 run.
  A-trail counts a W1 run containing the staying candidate, earlier than
  the site when in the same file. In another file the census checks
  reader coverage. The judge still needs to check include order and
  visibility. A missing or inconsistent cut counts as unanchorable.
  B2/B3 allow a counterfactual cut even when a later anchor does not
  exist yet. A cut also does not certify the resulting overload set,
  destination collisions or any post-image behavior.
- The largest remaining component joins recorded stay witnesses with
  surviving kind-35 ties and treats their edges as undirected for this
  census. It is ranked by owned stayers, then by total keys. Seed rows
  show the recorded reasons without incoming witnesses. This recovers
  the fold's observed holding chains without attributing every possible
  S4 alternative as a reason.

`summary.tsv` contains results and seed rows. A `fold` row gives the basis
digest, movers, owned units, percent moved, candidate cut rows and fixed pin
count. A `forwarders` row gives A-lead, A-trail, unanchorable, distinct
entities requested, distinct entities with a potential anchor, and
distinct (anchor, namespace, name) statements. For the 10% check compare
both the statement count and the distinct entity count against owned
units. `census.tsv` also lists the deduplicated site/candidate requests.
Keep that file on the hub because it includes the original paths.

The local closed-world control has two adjacent stayer/mover pairs. The
untouched basis reproduces 2/6 movers. B1, B2 and B3 each produce 4/6 and
two requests, one A-lead and one A-trail, covering distinct functions.
