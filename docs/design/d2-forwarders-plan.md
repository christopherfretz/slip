# D-2 boundary forwarders: work plan (2026-12-14)

Design for the next completeness lever after D-1 (judge by re-parse) and D-3
(residue). Read on Slip `116ea830b`, Kiln `0dd00a704`. Nothing was built or run
for this plan; the numbers come from the two kept D-1 stores (slice run
`llvm-mason-429712-...`, SupportTests run `llvm-mason-450830-...`) and from
the C-6 step 0 replay.

Sections: 1 evidence, 2 design, 3 packages (briefs are written to be pasted;
paths in them are repository-relative), 4 estimates, 5 near-zero risks,
6 Kiln requests, 7 open points for the coordinator.

---

## 1. Evidence

### 1.1 Where the stays come from (lib/Support slice, final round, 1416/2837)

`stay-explain.4` has 1,517 stay keys. First recorded reason:

| reason | keys |
|---|---|
| S6 `ordinary_lookup` (kind 35 edge) | 534 |
| S4 `adl:h_reach` | 295 |
| S7 `primary_to_dependent` | 217 |
| S6 `pin` | 213 |
| PhysicalFriend | 115 |
| S4 other (`h_op` 25, `h_imp` 19, `h_ent` 11, `h_named` 9, `h_dep` 3, `h_ro` 1) | 68 |
| S7 other (`dependent_to_primary` 34, `unit_text` 32, `unnamed_positional` 6) | 72 |
| S1g 2, S2 1 | 3 |

Walking each key to its root through the recorded `via`:

- 1,508 of 1,517 keys root in a pin.
- **285 keys stay through structural edges alone** (pin, S7, PhysicalFriend).
- **1,186 keys have a kind 35 edge as the cut nearest the root**; 24 an S4
  `h_ent`, 22 an S4 `h_reach`.
- Largest roots: `hashing::detail::hash_combine_range_impl` 324,
  `BitmaskEnumDetail::operator~` 308, `make_second_range` 204, `lower_bound`
  148, `SourceMgr` 124, `yaml::IO` 42.

Pins by round: 51 (round 1), 137 (round 2), 25 (round 3). Round 1's pins are
the intrinsic ones (declarator placement 23, macro body 16, spell 9, directive
4). Rounds 2 and 3 are mostly `spell_rejected` at references that cross the
boundary of the large stayer component that round 1's pins created.

### 1.2 SupportTests (final round 7, 1408/3889)

`stay-explain.7` has 2,638 stay keys.

- **Round 1, before any pin: 1,477 stay keys, 1,468 of them downstream of a
  kind 35 edge from one S2 root, `llvm::Value`** (declared in owned text,
  members defined in lib/IR, which the target does not build). One
  declared-only class costs 38 points through definition-time lookup alone.
- Final round: roots are pins (1,519 keys), `llvm::Value` (1,094), others 25.
  1,029 keys stay through structural edges alone; nearest-root cut is a kind
  35 edge for 1,145 keys and S4 `h_reach` for 439.
- Pins: 616 in round 1 (spell_rejected 237, macro_body 234, declarator
  placement 83, stay_not_honoured 52, directive 49), then 169, 32, 4, 2, 143.

### 1.3 What this says

1. The kind 35 edge is the amplifier on both targets. A stay (pin or S2) that
   reaches one non-member function reaches every template that found it, and
   through them every other function they found.
2. Pin-site forwarders alone would measure near zero: the pinned entity is a
   few hundred keys, its kind 35 closure is the thousand.
3. The attribution is single-parent (one recorded reason per key). The C-6
   step 0 replay (fold only, control pins) released at most +499 keys with
   every unwitnessed row released and the keep classes K1 to K6 and S4 still
   tied. So the fold-level gain of cutting **all** bridgeable kind 35 pairs
   lies between that (59%) and the structural bound (90%) on the slice. Only a
   replay tells which; that is step 0 of the first package.
4. S4 matters on SupportTests (439 keys) more than on the slice (46).
5. Not curable by a forwarder, on either target: an out-of-line definition
   under a using-directive (`declarator_placement_unknown`), a macro-written
   namespace opening (rule M, -177), directive visibility (-185, -197),
   explicit and partial specializations (S7), and S2 itself.

---

## 2. Design

### 2.1 Relation to C-6 (-170)

Same rows, different mechanism. C-6 drops a tie when recorded selections prove
it unnecessary. D-2 keeps the lookup result by writing a using-declaration, so
no evidence about selections is needed and no concession about dead templates
is made. D-2 must work without C-6. When both are in, a pair has one state:

```
PairState = Tie | Released (C-6 evidence) | Bridged (forwarder planned) | Reinstated (forwarder refused)
```

`Released` is checked first (no forwarder is written for it), then `Bridged`.
C-6 then lowers the forwarder count; it does not change correctness.

### 2.2 What a forwarder is in the output

A self-contained block at translation-unit scope, naming one function name of
one namespace across the root boundary, namespace path kept component by
component:

```cpp
namespace llvm { namespace sys { using ::mason::sys::swapByteOrder; } }   // old-root
namespace mason { using ::llvm::hash_value; }                              // new-root
```

The forwarder for an entity whose pre-image namespace is `R::p` is written in
`R::p` (old-root) or `R'::p` (new-root) and nowhere else. A forwarder in any
other namespace changes hiding and is never written.

### 2.3 Anchors

A using-declaration brings only what is declared before it, so the anchor
decides which overloads are brought.

| anchor | direction | where | brings | package |
|---|---|---|---|---|
| A-lead | old-root | in the W1 lead half of the stuck **holder's** stayer run, between the closing braces and the reopening | the moved overloads declared before the holder | 1 |
| A-trail | new-root | in the W1 trail half of the stuck **candidate's** stayer run, between the closing braces and the reopening | the staying overloads declared so far | 1 |
| A-after | old-root | after the **moved declaration**: close the new-root chain, the block, reopen the chain | that overload and the earlier ones, for every later lookup (ADL included) | 2 |
| A-alone | either | a block at a translation-unit-scope member boundary before or after a root opening that stays or moves whole, or before the first owned declaration that needs a fixed entity | as placed | 2, 4 |

A-lead and A-trail attach to the stayer, which is the minority side once
bridging works, and they sit at offsets the wrap planner has already
certified. A-trail is the direction document's rule 1 as written. **A-lead
deviates from rule 1** (which puts an old-root forwarder after the moved
declaration): for definition-time ordinary lookup it brings the same set, it
costs one declaration per (stayer run, namespace, name) instead of one per
overload, and the same C-post decides it. A-after is rule 1 and is needed
where every later lookup must see the name (ADL reach, pin sites), so it
comes with those rows.

### 2.4 Fold

In the kind 35 ingest, a pair that is statically bridgeable and not in the
run's reinstated set is recorded as a bridge pair instead of two
`ordinary_edges`. After the fixed point each bridge pair is read by its sides:

- both move or both stay: nothing;
- holder stays, candidate moves: an old-root request at A-lead;
- candidate stays, holder moves: a new-root request at A-trail.

A request with no anchor (package 1: a root opening that stays whole) turns
its pair back into an edge and the fixed point runs again; this repeats until
no request is unanchorable. The reinstated set only grows, so it terminates.

Static limits, recorded by the extract in the kind 35 row, each leaving the
pair a tie with a named reason: the candidate is in an unnamed namespace; the
candidate was found through a using-declaration that the pre-image already
has; the candidate's name is not a function or function template name at
namespace scope. Class members and explicit specializations never appear in
kind 35 rows. A collision with a destination resident is not decided
statically in Slip beyond what the basis already records (destination
residents by namespace and name); the rest is decided by C-post.

### 2.5 Certification (C-post only)

A forwarder is accepted only if, in **every** unit whose post-image holds it:

1. the post-image parse has no diagnostic the pre-image parse lacked;
2. verify passes with transparency for **declared** forwarders only: a found
   set element that is a declared forwarder's shadow compares as the entity it
   stands for, mapped by the rule; nothing else is weakened;
3. every site whose route goes through the forwarder is listed, with Kiln's
   own route record (`using_declaration_routes`); a site Kiln answers
   `Unknown` for refuses the forwarder.

Refused in one unit means reinstated for the run (the decision is the fold's,
so every unit that shares the header sees the same text). A refused forwarder
costs a tie, never a wrong image.

### 2.6 Why verify must change

In the post-image the definition-time set of a stuck template holds the
using-shadow, and a using-shadow is its own unit (`spec/digest.md` 3.2: its
discriminator is the key of the entity it stands for). The pre-image set holds
the entity. Without a rule, every bridged site differs, every forwarder is
refused, and the gain is exactly zero. Resolved references already strip
shadows (`ast.strip_shadow`); found sets (`UnresolvedLookupExpr`, operator
lookups, `Fact::Found`, `Fact::Oper`), type sugar (`TypeView::Using`,
`TemplateName::Using`) and the namespace-route rule of `spec/digest.md`
("route not known: it came through a using-declaration") do not.

### 2.7 Counting

Reported per run, beside moved % of owned and moved % of movable owned:

- `forwarders.declarations`: using-declarations written;
- `forwarders.names`: distinct (direction, namespace, name);
- `forwarders.entities`: distinct entities some certified site reaches
  through a forwarder;
- `forwarders.bridged_sites`;
- `forwarders.reinstated` by reason.

The kill check uses the larger of `declarations` and `entities` over owned
entities (the direction document's rule 1 writes one forwarder per forwarded
overload, so `entities` is the count it had in mind). Over 10% on any target
is reported as the kill criterion met.

---

## 3. Packages

Landing order 1, 2, 3, 4. Package 4 may run beside 3.

| # | title | depends_on |
|---|---|---|
| 1 | D-2a: kind 35 pairs are bridged by a certified forwarder instead of tied | none hard (see 7.2) |
| 2 | D-2b: S4 holds bridged; forwarders after a moved declaration and beside whole openings | 1 |
| 3 | D-2c: a forwarder before a pin where the ladder is exhausted (macro body, generated text, spell_rejected) | 1, 2 |
| 4 | D-2d: new-root forwarders for fixed (read-only) endpoints, measured on the real-shape targets | 1, 2 |

Hard rules, to be copied into every brief (they are repeated in brief 1 and
referred to by the others):

- **H1. No second reader, no fix-up infrastructure.** Nothing in Slip decides
  where a token starts, what a name looks up, or what a using-declaration
  would bring. Kiln is mutable: anything missing is a Kiln request with a
  minimal reproduction, filed the same hour, not Slip code.
- **H2. `wrong` 0 is absolute.** A forwarder is certified by C-post only (2.5)
  and every forwarder and every bridged site is listed in the report.
- **H3. Limits fall back to the tie**: class members, a collision with a
  different entity in the target namespace, explicit and partial
  specializations, unnamed namespaces; a namespace is forwarded per entity,
  never by a namespace alias.
- **H4. Every review finding's reproduction lands as a permanent test** (not
  a `zz` probe) in the round that fixes it.
- **H5. Report** moved % of owned, moved % of movable owned, and the forwarder
  counts of 2.7 with the 10% kill check.

---

### Package 1

**Title:** D-2a: kind 35 pairs are bridged by a certified using-declaration
forwarder (old-root and new-root) instead of tied; verify compares modulo
declared forwarders

**Brief:**

Goal. Today a definition-time ordinary lookup pair (fact kind 35: a template's
dependent unqualified name or operator, and one non-member function it found)
is a two-way stay edge: `crates/slip_reduce/src/fold.rs::fold_from_summary`
(arm `FACT_KIND_ORDINARY_LOOKUP`) inserts both directions into
`ordinary_edges`, and the fixed point spreads every stay through them
(`Came::Edge(.., "ordinary_lookup")`). On the lib/Support slice 1,186 of 1,517
stay keys are downstream of such an edge; on SupportTests one declared-only
class (`llvm::Value`) holds 1,468 keys through it in round 1. This package
replaces the edge, where possible, by a using-declaration across the root
boundary, so that one side staying no longer makes the other stay.

Rules for the whole package: H1 to H5 above (copy them in).

The output. A forwarder is a block at translation-unit scope:
`namespace <root> { [namespace <p> {] using ::<other root>::<p>::<name>; [}] }`.
It is written in the namespace that corresponds, component by component, to
the namespace of the forwarded function, and nowhere else. Old-root: the name
is `::<to>::...` and the block is in `<from>`. New-root: the reverse.

Step 0, first commit, before anything else is reviewed: a census replay.
Extend the fold replay that the C-6 step 0 used (branch
`probes/170-c6-stage0-hub`) with three variants on a kept store, fold only:
B1 every statically bridgeable kind 35 pair cut; B2 as B1 and S4 `ord_ns`,
`ord_udir` and `adl_ns` rows cut where one side stays; B3 as B2 and `h_reach`
cut. For each print movers of owned, the count of forwarder requests by anchor
(A-lead, A-trail, unanchorable), distinct forwarded entities, and the largest
remaining component with its seeds. Push it; the hub runs it and returns the
numbers. Continue if B1 is at least 65% of owned on the slice. If B1 is under
60% and B2 is at least 70%, say so before continuing: the S4 rows of the next
package then move into this one. If forwarded entities exceed 10% of owned in
B1, say so before continuing.

Part A, verify (trusted base). This part alone changes no number.

1. `crates/slip_model/src/declared.rs` (`Declared`): a new list `forwarders`,
   each entry the scope written in (namespace key), the namespace named by the
   qualifier (key) and the name. Container version, `validate`, and
   `spec/verify.md` section 2 follow. `crates/slip_cli/src/migrate_run.rs::
   build_declared` fills it from the fold's output.
2. `crates/slip_verify` (`compare.rs`, `run.rs`), `spec/verify.md` step 2 and
   step 2r: a post-image using-declaration unit and its shadow units that
   match a declared entry are exempt from `added` (as `created` is). Each is
   checked: scope and qualifier are counterparts under the rule with the same
   relative path; every shadow stands for a function or function template;
   the entity it stands for exists in the pre-image under the rule (it is not
   a destination resident: `existing`, scoped class 5). A failed check is a
   finding that names the forwarder.
3. Step 2r: in a found set of the post-image, an element that is a declared
   forwarder's shadow is replaced by the entity it stands for before mapping
   and comparison; duplicates collapse. The premise for a relaxed pass (equal
   selection rows) is unchanged. A shadow of anything not declared stays
   strict. The pre-image has no forwarders.
4. The entity a shadow stands for is read from the shadow's unit record. If
   the record does not carry it as a reference today, the digest writes it
   (`crates/slip_digest`, version bump, `spec/digest.md`); it is not recovered
   from key bytes.
5. Write the table of every stream position where a using-declaration or a
   shadow can appear (found sets, operator lookups, type sugar
   `TypeView::Using` and `TemplateName::Using`, the namespace-route rule,
   scope member lists, `clear` and `hider_refs` of the set-site rule), each
   marked "transparent for declared forwarders, because ..." or "strict". In
   this package only found-set elements are transparent; the rest stay strict,
   which refuses the unit and reinstates the tie. The table lands in
   `spec/verify.md`.

Part B, extract and fold.

1. `crates/slip_refactor/src/relocate/holds.rs::collect_ordinary_definition`:
   each kind 35 pair carries a bridge mark: bridgeable, or the limit
   (unnamed namespace; found through an existing using-declaration, which
   `Ast::shadow_using` already tells; not a namespace-scope function name).
   Payload change in `slip_model` (`LookupHoldsFact::
   from_ordinary_lookup_bytes` and its writer) and `spec/migrate.md` (kind 35).
2. `crates/slip_reduce/src/fold.rs`: `FoldOptions` gets `bridge` (on or off,
   and the reinstated set). Model it on `directive_fallback`
   (`slip_model::migrate::DirectiveFallback`, root extension
   `BASIS_EXT_DIRECTIVE_FALLBACK`): monotone, written into the basis as a
   root extension of its own kind, so a replay is deterministic. In the kind
   35 arm a bridgeable pair of two keyed units, not reinstated, goes to a
   bridge list instead of `ordinary_edges`, and its row is kept out of
   `all_lookup_holds` (otherwise the S4 rule and `check_holds` enforce it
   again). Pairs with a `Pinned` or `Fixed` side are unchanged
   (`ordinary_seeds`).
3. After the fixed point: requests by sides as in the design (holder stays
   and candidate moves: old-root at the lead half of the holder's stayer run;
   candidate stays and holder moves: new-root at the trail half of the
   candidate's stayer run; runs from `compute_stayer_runs`). A request whose
   unit lies in a root opening that is not mixed has no anchor in this
   package: its pair becomes an edge, the fixed point continues, and this
   repeats until stable. A new check `check_bridges` beside `check_holds`:
   every bridge pair with split sides has a request or is an edge.
4. The basis gets a part listing the requests: direction, file and stayer
   run, namespace, the candidate keys, the holder keys. `spec/migrate.md`
   4.3 (S6) and the basis section follow; 11.9's last sentence ("D-2
   forwarders are outside this decision") is replaced by the new order.
5. `stay-explain` and the stayer census name the three static limits and
   `no_anchor` as reasons of an `ordinary_lookup` stay, so the triage shows
   why a pair was not bridged.

Part C, emission (map phase). New file
`crates/slip_refactor/src/relocate/forwarders.rs`, called from
`relocate/wrap.rs::plan_root_wraps` where a run's halves are built.

1. The blocks of a run go inside its half, between the closing braces and the
   reopening (`half_pieces` takes a middle section): lead half for old-root,
   trail half for new-root. They are part of the half's `InsertClaim`; the
   claim's `subjects` gain the pair's units. The offset is the half's, already
   certified by `certify_run` or `certify_directive_run`, and through them by
   `Unit::placement_admissible` (`crates/slip_kiln/src/parse.rs`, over
   `kiln_driver::placement_admissible`). No new offset is chosen here.
2. Pieces: `Piece::Literal` for `namespace`, braces, `using`, `::` and `;`,
   `Piece::Identifier` for namespace components, and the function's name as
   the requalifier already writes a globally qualified name of an entity
   (`relocate/requalify/spell.rs`); operator names included. No second name
   printer, and no source bytes are read to build the text.
3. One block per (run, direction, namespace, name), in a fixed order
   (namespace path, then name) so every unit writes identical bytes.
4. Old-root static guard where the fold can know it: a request is emitted
   only if every observer of the anchor file has at least one moved candidate
   of that namespace and name in the holder's rows; else the pair is
   reinstated with reason `not_declared_before`. Where the fold cannot know,
   the parse decides (an ill-formed using-declaration in any unit refuses it).

Part D, judge, loop and report.

1. `crates/slip_cli/src/migrate_run.rs` (`next_step`, `RunPins`) and
   `migrate_run/judge.rs` (`Counts`): a refusal is attributed to forwarders
   first: (a) a verify finding at a holder of a bridged pair or at a
   forwarder's own units; (b) a parse diagnostic located in a forwarder
   block's bytes of the post-image; (c) a failed check of Part A.2. Those
   pairs join the reinstated set and no pin is taken for that finding. A flag
   like `RefusalPins::fallback_grows` makes the next round re-plan. Anything
   else is handled as today.
2. Bridged sites. New wrapper `crates/slip_kiln/src/using_routes.rs` over
   `kiln_driver::using_declaration_routes(ast, sm, id: WrittenRefId, rename)`
   and `kiln_driver::spec_using_declaration_routes(ast, sm, id: SpecRefId,
   rename)` (Kiln `spec/ast.md` 18.16.6; `rename` only selects the identity
   keys returned, so the post-image passes the inverse rule to get keys that
   compare with the pre-image). In the judge's post-image parse, every
   reference whose found declaration is a shadow of a declared forwarder is
   asked. `Selected`, `Several` and `Definition` give the chain
   (`UsingDeclarationBinding::chain`, `entity_key`) and the site is listed;
   `Unknown(..)` or a `Definition` candidate that is `Err(..)` refuses the
   forwarder. Sites that lean on a forwarder without having asked for one (a
   non-dependent reference in the same run that now resolves through it) are
   listed the same way.
3. Store file `forwarders-explain.<round>`: one line per forwarder (id,
   direction, file, offset, namespace, name, entities brought, holders
   served, certified or reinstated with reason) and one per bridged site.
   Summary JSON (`render_summary_json`): the counts of 2.7, `moved_pct`, and
   `moved_pct_movable` if absent (owned minus S1g, S2, S3, S8 and explicit
   specializations of read-only primaries, with their S7 dependents; print
   both denominators). `kill` is true when the larger of declarations and
   forwarded entities exceeds 10% of owned.
4. `slip migrate` gets `--forwarders=off|on` (default on once the package
   lands; the option exists so a control run is one flag).

Tests (permanent, named for the shape; end-to-end ones are compared with
clang as the existing migrate tests are):

- holder pinned, candidate moves: one old-root block at the lead half, equal
  found set, same callee in clang; candidate pinned, holder moves: one
  new-root block at the trail half;
- a chain pin, holder, candidates, their holders: only the pin and its
  structural closure stay;
- nested namespaces, a nested-name opening (`namespace a::b {`), operators,
  function templates, an overload set half moved and half staying, both
  directions for one name in one file;
- each limit gives a tie, its reason, and no forwarder: unnamed namespace;
  found through an existing using-declaration; an opening that stays whole;
  a destination resident of the same name, as a function (the set gains it)
  and as a class (ill-formed);
- two units, one header, the candidate declared before the holder in only
  one: reinstated in both, both verify;
- an overload declared after the stuck holder is not brought and was not
  found before; ADL at instantiation still finds it;
- verify, each a refusal: an undeclared using-declaration in the post-image;
  a declared forwarder whose shadow stands for a resident; a forwarder in the
  wrong namespace (a mutant of the planner) that hides an outer overload; a
  forwarder that changes which overload a non-dependent call selects; a
  pre-existing using-declaration on both sides stays strict; mutants of the
  comparator's new branch are killed;
- the reinstated set survives rounds, is in the basis, and a replay of the
  store gives the same fold;
- the report lists every forwarder and bridged site; the kill flag is set by
  a fixture that forwards over 10%.

Done means: the tests above; `spec/migrate.md`, `spec/verify.md`,
`spec/digest.md` updated in the same change; and the hub's two runs on the
pushed head (lib/Support slice and SupportTests, control = main with
`--forwarders=off`) show `wrong` 0, compile failures not above control, and
moved % of owned from 49.9% to at least 70% on the slice and from 36.2% to at
least 55% on SupportTests, with the forwarder counts printed. You cannot run
the corpus; push the head and say it is ready to measure. If the slice gain is
under 10 points, stop and send the largest remaining component with its
seeds from the census rather than tuning.

**review_notes:**

- Part A is the trusted base: attack it first. Can any undeclared
  using-declaration, or a declared one that brings a destination resident, a
  class, a variable, or an entity of another namespace, pass? Is the shadow's
  entity read from a record, never rebuilt from key bytes or by a lookup in
  Slip? Does transparency reach anything other than found-set elements? Does
  a pre-existing using-declaration compare exactly as before (no digest
  change for the pre-image unless Part A.4 was needed, and then on both
  sides)?
- Build a post-image by hand where the forwarder makes a different overload
  win at a non-dependent call, at a dependent call at instantiation (ADL
  through a staying type now finds the shadow), and through hiding in a
  nested namespace. Each must be refused. Compare with clang.
- Found sets: is the post-image set the image of the pre-image set at every
  bridged site, including overloads declared between the forwarder and the
  holder, and two holders in one run with different sets?
- Second reader and fix-up infrastructure (H1): any code that predicts what a
  using-declaration brings, walks a namespace for a name, or scans text for a
  position is a finding, with the Kiln request it implies.
- The fold: is the reinstated set monotone and in the basis; is a bridged row
  truly out of `all_lookup_holds` and `check_holds`; does a pair with a
  pinned or fixed side still seed; does the unanchorable loop terminate and
  give the same result in any unit order; is the decision per run and not per
  unit (shared header, two units, different include orders)?
- Attribution: can a refusal caused by a forwarder be taken as a pin instead
  (the stay then becomes permanent and hides the cause), or a refusal caused
  by something else reinstate a healthy forwarder?
- Does every limit of H3 have a test that shows the tie? Does the report list
  every forwarder and every site that leans on one, including sites that did
  not ask for it?
- CI cost, head against main, per step and per test binary (CPU as well as
  wall).

---

### Package 2

**Title:** D-2b: S4 lookup holds are bridged like kind 35; old-root forwarders
after a moved declaration (A-after) and beside whole openings; qualified
dependent names through a forwarder

**depends_on:** package 1.

**Brief:**

Goal. After package 1 the kind 35 edge no longer spreads a stay, but the S4
rule (`crates/slip_reduce/src/fold.rs`: `S4Adl::step_stay`,
`route_is_alive`, `row_is_alive`, `reach_is_lost`) still makes a peer stay
for every kind 7 hold with one side staying, and a root opening that stays
whole cannot carry a forwarder. On SupportTests 439 stay keys have an
`h_reach` hold as the cut nearest their root. Rules H1 to H5 of package 1
apply unchanged.

1. Two more anchors in `relocate/forwarders.rs`:
   - A-after (old-root): at the member boundary after a moved declaration,
     insert: close the new-root chain, the forwarder block, reopen the chain.
     The offset is asked of `Unit::placement_admissible` and must answer the
     opening that holds the declaration; a refusal reinstates the pair. One
     per moved redeclaration that adds an overload some staying text must
     find.
   - A-alone: a block at translation-unit scope immediately before or after
     a root opening that stays or moves whole. Same placement question at the
     opening's first and last offset.
   With A-alone, package 1's `no_anchor` reinstatement goes away where the
   placement is admitted. When an A-lead forwarder was reinstated for
   `not_declared_before`, A-after is tried for the same pair in the next
   round before the tie is final.
2. Fold: a kind 7 row with exactly one side staying is bridged, not enforced,
   when a forwarder covers its route: `ord_ns` and `ord_udir` as kind 35 (the
   forwarder goes in the namespace that holds the found function; a
   using-directive that nominates it then sees the shadow); `adl_ns` with
   found F and bringer B: F moved and B stays gives an old-root A-after
   forwarder in the namespace of B (argument-dependent lookup honours
   using-declarations in an associated namespace); F stays and B moves gives
   a new-root forwarder at F's trail half. `route_is_alive` gets a third
   answer, alive through a bridge, with the same reinstated-set mechanics as
   package 1. `h_op`, `h_imp`, `h_ent`, `h_named` rows are bridged only when
   every one of their routes is one of the above; otherwise they stay ties
   with the reason counted.
3. `h_reach` (a potential reach, not an observed lookup) is bridged on
   demand only: when the census of package 1 (variant B3 against B2) shows it
   holds more than 2% of owned on a target. It costs one A-after forwarder
   per reachable overload, so its forwarder count is printed separately and
   the kill check is read after it.
4. Verify and digest: the namespace-route rule of `spec/digest.md` (a
   qualified dependent name whose member came through a using-declaration is
   "route not known" and writes every view key) takes the route from
   `kiln_driver::spec_using_declaration_routes` when the using-declaration is
   a declared forwarder, and is transparent for it; `Unknown` keeps today's
   answer. The ADL side of a bridged call is read from
   `UsingDeclarationRoutes::Selected { adl, .. }` (`AdlUsingRoutes::Known`
   lists the site; `Unknown` refuses the forwarder).

Tests: each route kind with each side staying; an operator found only by ADL
through a staying class with the operator moved (and the reverse); a
using-directive route; a whole opening that stays with a stuck template
inside; A-after between two overloads where a later stayer must see only the
first; A-after refused inside a macro invocation and inside a conditional
group gives the tie; a qualified dependent name `R::f(x)` through a
forwarder; clang agrees on each.

Done means: the tests; specs updated; the hub's runs show `wrong` 0 and a
gain over package 1's head that the census predicted within a third (if the
census said S4 holds under 1% of owned on both targets, this package is cut
down to items 1 and 4 and says so). Report the forwarder counts with
`h_reach` separate.

**review_notes:**

- ADL is where a forwarder can add a candidate: for every bridged `adl_ns`
  and `h_reach` row, is the post-image candidate set at every instantiation
  the image of the pre-image set, and is the same function selected? Try a
  better match that only the shadow brings, a template and a non-template of
  the same name, and an inline namespace.
- A-after splits a mover run. Does the new wrap pair meet every rule a W1
  pair meets (directive balance, macro invocations, linkage specifications,
  nested-name openings)? Is the offset Kiln's answer, with the opening
  compared, and never computed from text?
- Is `route_is_alive`'s new answer ever given to a route whose forwarder was
  not written or was refused?
- `h_reach`: is it off unless measured, and counted separately?
- The digest's namespace-route change: can a non-declared using-declaration
  get a "known" route it did not have before?
- H1 to H5 as in package 1; CI cost head against main.

---

### Package 3

**Title:** D-2c: where the respell ladder is exhausted (macro body, generated
text, spell_rejected) an old-root or new-root forwarder is tried before the
pin; types, templates and variables included

**depends_on:** packages 1 and 2 (anchors A-after and A-alone).

**Brief:**

Goal. The direction's order at a site without a certificate is: ladder, then
a D-2 forwarder, then a pin, then residue. Today the forwarder step is
missing, so a reference that cannot be respelled (it sits in a macro body, in
generated or rebuilt text, or every rung of the ladder was refused) pins an
entity, and the pin keeps the entity and its structural closure in the old
root. After packages 1 and 2 these pins and their closures are most of what
still stays. Rules H1 to H5 apply.

1. `crates/slip_cli/src/migrate_run.rs` (`RunPins`, `pins_explain_text`) and
   `crates/slip_refactor/src/relocate/requalify/` (`propose.rs`, `judge.rs`):
   for a site refused with `spell_rejected`, `macro_body` or a generated-text
   reason, before a pin is taken, request a forwarder for the referenced
   entity: old-root (A-after, after its moved declaration) when the
   unedited text is on the staying side or names the old path; new-root
   (A-trail or A-alone) when moved text cannot be respelled to a staying
   entity. The request joins the same monotone bridge state; the next round
   plans with the site left as written.
2. Entity kinds: functions and function templates as before, and now class
   types, class templates, alias and variable templates, variables,
   enumerations, typedef and alias names, concepts. Never: class members,
   enumerators, namespaces, explicit or partial specializations, deduction
   guides, anything in an unnamed namespace. The verify check of package 1
   Part A.2 is widened to these kinds with the same conditions.
3. Verify transparency for the strict positions that these kinds reach
   (the table of package 1 Part A.5): `TypeView::Using` and
   `TemplateName::Using` sugar whose shadow belongs to a declared forwarder
   compare as the entity named. Each position is added with its reason and a
   test; positions not added stay strict.
4. Certification is the same C-post. Text that redeclares the name in the
   old root (a forward declaration `namespace R { class N; }` in staying
   text, an explicit specialization `template<> struct R::N<X>`) is
   ill-formed or declares a new entity in the post-image; the parse or
   verify refuses, and the pin is taken as today.
5. `pins-explain` gains, per class, how many sites were cured by a forwarder
   and how many fell through to a pin, with the refusal reason.

Tests: a moved class named in a macro body that stays; a moved function
named in generated text; a `spell_rejected` site (each rung refused) cured;
a staying type named from moved macro text; each excluded kind gives the pin;
a staying forward declaration of the forwarded class gives the pin; a
specialization of a forwarded template gives the pin; a class and a function
of the same name; clang agrees on each.

Done means: the tests; specs (`spec/migrate.md` 11.4 and 11.9: the order
ladder, forwarder, pin, residue); the hub's runs show `wrong` 0, the pin
counts of `spell_rejected` and `macro_body` down by at least half against
package 2's head on both targets, and the moved % gain reported with the
forwarder counts. If pins of those two classes are already under 1% of owned
after package 2, do only items 1, 2 and 5 for functions and say so.

**review_notes:**

- A type forwarder is stronger than a function forwarder: it changes what
  every later unqualified or old-path mention means. For each new kind, can
  the post-image name a different entity anywhere (a class and a function of
  one name, an injected class name, an elaborated specifier, a friend
  declaration that would now declare something new in the old root, CTAD, a
  template template argument)?
- Is each newly transparent stream position justified, tested with a
  negative, and limited to declared forwarders?
- Does a site cured by a forwarder appear in the bridged list, and does an
  entity cured this way count as moved only when its declaration moved?
- The forwarder count: this package can push it over the kill line. Is the
  count per target printed before and after?
- No pin may be dropped without a certified forwarder in every unit that
  holds the site. H1 to H5; CI cost.

---

### Package 4

**Title:** D-2d: new-root forwarders for fixed endpoints (a read-only
old-root dependency found by moved code), measured on the dependency-stays
targets

**depends_on:** packages 1 and 2.

**Brief:**

Goal. When a moved template's definition-time lookup, or ADL through a moved
type's namespace, found a function of a read-only dependency that stays in
the old root, the fold seeds a stay today
(`crates/slip_reduce/src/fold.rs::fold_from_summary`, `ordinary_seeds`, arm
`ordinary_lookup`; and S4 rows with a fixed side). In the real shape (a
dependency that never migrates) this keeps every such template in the old
root. A new-root forwarder cures it: `namespace <to> { using ::<from>::N; }`
in owned text before the first owned declaration that needs it. Rules H1 to
H5 apply.

1. Fold: a kind 35 pair or a bridgeable S4 row with one keyed side and one
   `Fixed` side (not `Pinned`) becomes a new-root request instead of a seed,
   under the same static limits and reinstated set.
2. Anchor: A-alone in the owned file that holds the first needing
   declaration, at translation-unit scope before the root opening that holds
   it, asked of `Unit::placement_admissible`. One per (owned file, namespace,
   name), and only where the read-only declaration is visible in every
   observer of that file (the rows say so); otherwise the tie.
3. Verify: the check of package 1 Part A.2 accepts a shadow that stands for a
   read-only entity of the old root only for a new-root forwarder, and
   refuses one that also brings a new-root resident of that name that the
   pre-image lookup did not find.
4. The reverse fixed case (a dependency already in the new root, found by
   staying owned text) is the mirror image with an old-root forwarder; do it
   only if the targets show the row.

Tests: a read-only `R::f` found by a moved template (ordinary and ADL); two
owned headers needing it, each gets its own block; the dependency header not
included in one observer gives the tie; a new-root resident of the same name
gives the tie; clang agrees.

Done means: the tests; specs; on the lib/Support slice and SupportTests the
numbers do not move (no fixed old-root functions there; say so in the
handback); on the hub's `tp.dependency-stays` target and the real-shape
targets the moved % of owned and of movable owned rise, with `wrong` 0 and
the forwarder counts printed.

**review_notes:**

- A read-only header is not ours to wrap: is every forwarder in owned text,
  after the read-only declaration in every observer, and before the first
  use?
- Two views of one namespace is the normal case here (the new root already
  has residents). Can a forwarder merge a read-only overload set with a
  resident set at any site that did not see both before?
- Does `Pinned` still seed? Does a fixed side with a class member or a
  specialization still tie?
- This package measures zero on the two headline targets by construction;
  the review should ask for the real-shape numbers, not accept the headline
  ones. H1 to H5; CI cost.

---

## 4. Estimates (moved % of owned after each package)

Baseline: slice 49.9% (1416/2837), SupportTests 36.2% (1408/3889). Ranges are
wide on purpose; the census in package 1 step 0 replaces them with numbers
within a day.

| after | lib/Support slice | SupportTests | reasoning |
|---|---|---|---|
| 1 | 72 to 86 (about 80) | 55 to 72 (about 62) | Slice: fold-level bounds are 59% (C-6 V3) and 90% (285 structural keys). Pins should fall, because rounds 2 and 3 (162 of 213 pins) were crossings of the component that round 1 made. Minus S4 still tied, pairs reinstated by C-post (assume 10 to 20%), and openings that stay whole. SupportTests: the 1,468-key round 1 component from `llvm::Value` goes; what remains is 1,029 structural keys under the final pins, S4 `h_reach` (439) and the pins that do not depend on the component (macro_body 234, declarator about 100, directive about 50). |
| 2 | 80 to 90 (about 86) | 65 to 80 (about 72) | S4 nearest-cut keys (46 and 464), openings that stay whole, A-after as the second try for `not_declared_before`. |
| 3 | 86 to 94 (about 90) | 75 to 88 (about 82) | Cures `spell_rejected` and crossing `macro_body` pins and their S7 closure. Does not cure declarator placement, directive visibility or macro-written openings. |
| 4 | no change | no change | No fixed old-root functions on these two targets. Measured on `tp.dependency-stays` and the real-shape targets. |

With -177 (rule M) SupportTests gains about 4.7 more points (184/3889). The
remainder to the 90s on SupportTests is not forwarder work: out-of-line
definitions under using-directives (Kiln or D-1), -185 and -197, and the S2
class itself with its members, which belongs in the movable-owned
denominator, not in moved %.

Forwarder count, expected on the slice: 60 to 250 declarations, 150 to 400
forwarded entities (operator overload sets: one stuck template that writes
`<<` forwards every `operator<<` it saw). That is 5 to 14% of owned by
entities. **The direction's proof line of 1% will not be met on this corpus,
and the 10% kill line may be touched by the entity count.** C-6 is what
lowers it (a forwarder nobody selects through is not needed). This should be
told to the operator with the census numbers, before package 1 is finished.

## 5. Packages that may measure near zero alone

- **Package 1, Part A alone** (verify) measures exactly zero, and Parts B to
  D without it measure zero or a loss (every forwarder refused, one round
  wasted each). They are one package for that reason. If a smaller review
  unit is wanted, split Part A out as its own package and land the two as a
  stack; do not judge Part A by moved %.
- **Package 1 without S4**: if the census shows B1 near control and B2 much
  higher, S4 takes over the spine when kind 35 is cut. Then item 2 of package
  2 (`ord_ns`, `ord_udir`, `adl_ns`) moves into package 1 before it lands.
  The step 0 gate says when.
- **Package 3 before 1** would measure near zero (the pin's closure through
  kind 35 stays). After 1 and 2 its gain depends on how many crossing pins
  remain; if under 1% of owned, it is cut down as its brief says. Decide from
  package 1's `pins-explain`.
- **Package 2 on the slice** may measure 1 to 3 points only; its value is on
  SupportTests and in A-after, which 3 needs.
- **Package 4** is zero on both headline targets by construction. It pairs
  with the real-shape measurement (partial move, dependency stays), which is
  the operator's actual case.
- **Order of 2 and 3**: default as listed. If package 1's judged run shows
  crossing pins holding more than S4 does on SupportTests, swap them; 3 then
  needs A-after, so item 1 of package 2 moves with it.

## 6. Kiln requests

None blocks package 1: `using_declaration_routes`,
`spec_using_declaration_routes` and `placement_admissible` are in the pinned
Kiln and are enough for certification, listing and placement. Conditional
requests, to file with the reproduction when the stated condition is seen:

1. **A forwarder preview** (efficiency; file if more than 20% of package 1's
   forwarders are reinstated for `not_declared_before` or a collision). Ask:
   at a file offset, for a target namespace and a name, would
   `using ::Q::name;` be well-formed, and which declarations would it bring,
   as identity keys. Today the answer costs a judged round per refusal and
   the include-order case cannot be known without parsing every observer.
   Sketch:
   ```cpp
   // a.h
   namespace mason { void f(int); }
   namespace mason { struct g; }
   // at offset X in b.h (which does not include a.h in every unit):
   //   preview(X, ::mason, f) -> [key(mason::f(int))]   or NotDeclared
   //   preview(X, ::mason, g) -> NotAFunction(key)
   // and with `namespace llvm { void f(int); }` after X: Conflict(key)
   ```
2. **ADL through a forwarder at an instantiation** (package 2; file if
   `AdlUsingRoutes::Unknown` is the answer at more than a few bridged sites).
   Ask: the selected callee of an instantiated dependent call reports the
   using-declaration chain when ADL reached it through a using-declaration in
   an associated namespace.
   ```cpp
   namespace mason { struct M {}; void f(M); void f(int); }
   namespace llvm  { struct T {}; using ::mason::f; void f(T);
                     template <class X> void h(X x) { f(x); } }
   void g() { llvm::h(llvm::T{}); llvm::h(mason::M{}); }
   // want, per instantiation of h: the callee, and for a callee reached
   // through llvm's shadow, the chain [shadow, using-declaration, entity].
   ```
3. **Placement at translation-unit scope beside an opening** (package 2,
   A-alone; file only if `placement_admissible` refuses or gives no record at
   the offset just before a root opening's `namespace` keyword or just after
   its closing brace in plain text).
   ```cpp
   #include "x.h"
   /*X1*/namespace llvm { template <class T> void h(T t) { f(t); } }/*X2*/
   // want Ok at X1 and X2 with the translation-unit scope as the opening.
   ```
4. Not new, and not D-2's: WP-5165, WP-5243, WP-5249, WP-5250 serve C-6.

## 7. Open points for the coordinator

1. **The kill count's reading.** "Forwarders for more than 10% of owned
   entities" can be read by declarations or by forwarded entities; the plan
   reports both and checks the larger. Worth one plain question to the
   operator with the census numbers: the entity count on LLVM is mostly
   operator overloads behind a handful of declarations.
2. **Soft ordering against in-flight work.** No hard dependency. Package 1
   makes the namespaces split much more (many small stayer runs), which
   raises wrap refusals of the kinds -185 and -197 cure; land -197 first if
   it is ready, otherwise expect `stay_not_honoured` in the YAML files. -170
   (C-6) and package 1 both edit the kind 35 arm of the fold: whichever lands
   second takes the `PairState` order of 2.1. -177 edits the opening planner;
   the new module `relocate/forwarders.rs` keeps the overlap in `wrap.rs` to
   one call and one parameter of `half_pieces`.
3. **Round budget.** Each refused forwarder costs a round (default 8). If
   the first judged run ends on the round limit with forwarders still being
   reinstated, raise the limit for the measurement and file Kiln request 1.
4. **Output shape.** A lead half becomes, for example,
   `} namespace llvm { using ::mason::operator==; } namespace llvm {`. The
   blocks are listed in the report; a later change can merge adjacent blocks
   of one namespace into one, which is cosmetic and not planned here.
