# M4 trusted base: the gaps G-dep, G-pat and G-str (WP-179, M4-VD), revision 2

The design `docs/wp/WP-179.md` asks for: three changes to what `slip verify` accepts, exact enough to cut packages from. Context: `docs/design/09-namespace-migration.md` §12.3 and `docs/design/08-transform-api-v1.md` §9 (whose `requalify`, `spell` and `identifier` edits "get no hole" and so need all three). Written on Slip `b82553a8`, Kiln read at the pin `040bc36bf`.

**Revision 1** takes the independent review in full (MF1 to MF4, S1 to S7, N1, N4) and the coordinator's rulings on O1 to O8 (§10). What changed: sites are marked per candidate and carry a payload digest each (§1.1); an admitted G-dep node is a site that keeps its set (§2.2); G-pat's gate is a namespace rule *used in this observer* and a condition on the elements that differ (§3.3); the witness is per changed site, over the run, and its absence is residue, with no new flag (§3.3); a G-str span is claimed on both sides (§4.2); four packages (§7). **Revision 2** is one change, by ruling on P2: an element of a namespace that only encloses a rule's namespaces is accepted in the hiding case alone (§3.1, §3.3).

**What was read and run.** Read: the files the package lists, Kiln `spec/ast.md` §18.9, §18.12, §18.13 and `spec/pp.md` "Origin" and "Made tokens". **Nothing of Slip or Kiln was run**; every statement about what Kiln records is from its specification and is a stage 0 probe of the package that builds on it (§7). Run with `clang++-19 -std=c++2c`, by the designer and the reviewer: the language facts of §2.4, §3.4 and §4.1.

**WP-154 is not built.** Its design (`spec/landed/edits/WP-154.md`, below "154") is taken as it stands: `Declared.tokens`, the join of §1.7, the witness of §6.6, cover of §6.7, the sections `token_use` and `watched_rows`. This note amends it in two named places (§1.5, §2.3).

## 0. Decided, corrected, rejected

| | |
|---|---|
| **Decided** | G-pat and G-str share one mechanism, the **relaxed pair** (§1): a second digest of a unit, computed by the verify job in both of its parses, under which a pair of units that differ is compared again. No shard's `digests` changes; `scheme` stays 3. |
| **Decided** | G-dep is a second kind of token, mapped by the post-image walk to the pre-image's form, so that condition (ii) is equality of the pattern's bytes and of the set's payload, and needs no pre-image fact (§2). |
| **Decided** | "Selection equal" is a comparison of Kiln's per-specialisation rows of both images at every set site, G-dep's included (§3.2). It is two-sided, which 154 §6.2 names and does not build. |
| **Decided** | A pattern difference with no row anywhere in the run is **residue** (`verified_with_residue`), as 154's `not_instantiated` is. No new strict flag (review MF4; it replaces the package's "note, finding under the strict flag", which named a flag 154 does not have). |
| **Decided** | G-str's marker carries the claim of the edit, and a marked string is accepted only where that claim holds in the same observer **in both images** (§4). |
| **Decided** | All three are gated on a namespace rule, each in the trusted base (§5.1). The gate may later be lifted for G-str only; never for G-dep or G-pat. |
| **Corrected** | Item 2 of the package says G-pat "applies to any moved pattern". It applies to **any unit**: a pattern that stays loses the movers from its set. Kept by ruling, with §3.3's condition on the elements that differ. |
| **Corrected** | 09's cut (V2 = G-dep and G-pat, V3 = G-str): §7 cuts four packages, and takes 154 off the path to rung 1. |
| **Rejected** | Found sets moved out of every unit digest into a side digest (as names are, WP-112): changes every pattern's digest and `scheme`, and a run without a namespace rule would depend on a second comparison. |
| **Rejected** | Relaxed digests in the map shard: the map phase cannot know the edit ranges, and any accepted difference makes group sums differ, so the verify job parses the pre-image again anyway (`spec/verify.md` §5.2 step 4). |
| **Rejected** | A string compared by a byte diff the trusted base makes itself; G-dep accepted by row comparison without 154's witness; `--strict-patterns`. |

## 1. The relaxed pair

### 1.1 Candidates, sites and the relaxed digest

A walk can be given `Relax { rules, edits }`: the declaration's namespace rules (never empty) and the markable edits of §4.2. It is given by the verify job to the post-image walk of `spec/verify.md` §5.2 step 1 and to the pre-image walk of step 4, and by the pair runner. **No other walk has it**: not the map phase, `slip parse`, `records` or `query`.

**Inputs (S7).** With `Relax`, both parses are made with Kiln's written-reference table (pattern nodes and per-specialisation rows) and its preprocessing record on. A parse that lacks the first has no set site, one that lacks the second no string site (counted, `digest.relax.no_tables`): every candidate is then strict, which is a finding wherever something differs. For a `QToken`, 154 §1.7 step 0 stands (`unverifiable`).

A **candidate** is a place of a unit's bytes that is fixed by the node kind alone: (S) the found-set payload of an `UnresolvedLookupExpr` and the payload after the presence bit of an expression's `oper_lookups`, and the payload of a `Found` or `Oper` entry of the unit's own fact list; (L) the row of a `StringLiteral`. A candidate counts only when its bytes go into the stream the unit's `finish(UNIT_TAG)` hashes (154 §6.6 step 10, seat conditions 1 and 2, step 3c: full walk, the unit's own stream, no key, no type digest, no profile frame, not numbering) or it is an entry of the unit's own fact list (`spec/digest-kinds.md` §4.4 rule 6).

`stream'` and `list'` are the unit's strict stream and fact list with, **at every candidate, one byte before the payload**: `0` not a site, the strict payload follows; `1` a set site, nothing follows (§3.1); `2` a string site, the marked content follows (§4.2). A candidate that fails any condition of its kind gets `0`. `list'` is written when the strict list is due or an entry is a site.

```
relaxed(U) = H("slip.relaxed.v1",       lp(stream') ‖ lp(list') ‖ lp(sel))        lp(x) = uv length, then x; sel is §3.2
frame(U)   = H("slip.relaxed.frame.v1", lp(stream') ‖ lp(list'))
RelaxedUnit := class, key, digest       the unit, by its strict digest
               relaxed, frame: digest
               sites: list<Site>        in the order of stream', then list'
Site := kind: uv                        1 set, 2 string
        payload: digest                 H("slip.relaxed.payload.v1", the strict payload bytes the byte replaced)
        keep: bool, rows: uv, hider: bool, elems: list<(ref: bytes, scoped: uv)>     kind 1: §2.2, §3.1 to §3.3; elems ascending by ref
        marks: list<uv>                 kind 2: the claims of its markers, in order
```

A determinate unit with at least one site has a `RelaxedUnit`; the walk returns them for the groups it gives detail for. The strict digest, the key, the names digest, every memo, counter and cause of a unit are what they are without `Relax` (a pair and a mutation pin it). Nothing of this is in a `digests` section.

**The encoding is one-to-one (S2).** The strict stream is a prefix code of the tree (154's "equal bytes are equal trees with equal references" rests on that). A reader of `stream'` knows from the node kind where a candidate is, reads the byte, and then reads a strict payload, nothing, or a marked content (whose parts are counted and length-prefixed, §4.2); so equal `stream'` are equal trees outside the sites, with sites at the same candidates and of the same kinds. The three parts of `relaxed` are length-prefixed, so equal `relaxed` is equal `stream'`, equal `list'` and equal `sel`. A count can never be read as a site byte: the byte is always there.

### 1.2 The comparison: step 2r of `spec/verify.md` §4

After step 1a (WP-143, when built) and before a finding of step 2 or 3 is made. For a key `k` that is not indeterminate, in `D` or in `V`:

> If each image has **exactly one unit** for `k` (one digest of multiplicity one in `R(k)` and in `A(k)`), `k` is not exempt by `changed`, neither image has an alternate for `k`, both units have a `RelaxedUnit`, their `relaxed` are equal, and every site passes, the pair is an **accepted difference**: no `changed` and no `derived_changed`. Otherwise the finding is made as today.

A site passes when its payloads are equal; or it is a set site that §3.3 accepts (never one with `keep`); or it is a string site that §4.3 accepts. If no site's payloads differ the strict digests could not have differed: the job fails as for a `CompareError`.

- Step 4, `removed`, `added`, `indeterminate` and the one-sided derived rules are untouched. §4.1 is untouched: `G` is computed from the strict sums, and a relaxed pair is always in `G`. Equal sums verify as today, with nothing accepted.
- `Comparison` gains `accepted: Vec<Accepted>`; `verdict` ignores it, as it ignores `notes`.

### 1.3 What the verify job writes

A new section of a verify shard, `relaxed`, present when the outcome is `ok`, the state is `verified` or `mismatch` and at least one pair was accepted:

```
Accepted := class: GroupClass, key: KeyId, relaxed: digest
            pattern: digest             H("slip.relaxed.pattern.v1", class, key, frame, then per set site: pre payload, post payload)
            changed: list<(index: uv, rows: uv)>   the set sites whose payloads differ, ascending; rows is the post-image's
            strings: uv                 string sites whose payloads differ
            file: bytes, name: str      as a finding's (spec/verify.md §6.1)
```

Strictly ascending by `(class, key)`. The fold takes a shard as this run's only if every entry has `changed` not empty or `strings > 0`; **with no namespace rule in the declaration `changed` is empty and `strings` is 0 (S4)**; `changed` is not empty only where the shard's `rule_use` has a namespace rule with a count above 0; and `strings` is 0 when the image is not an overlay with spans. Counters: `verify.relaxed.accepted`, `.patterns`, `.strings`, `.refused` (both records, not accepted), `digest.relax.sites.sets`, `.strings`, `.not_admitted`.

### 1.4 Cost (N4)

Where the sums are equal: nothing. Where they differ the job already parses the pre-image (step 4), and today most observers of a migration do, while indeterminate units open every group. What is new: recording in the step-4 parse (written references, rows, the preprocessing record), a second hash over the units that have a candidate in both walks, one row lookup per set candidate and one origin lookup per literal. The comparison is per pair of units, never per pair of instantiations. **To measure at rung 1**: verify's worker-seconds against 09 §13.4's 20 (it fits only if Demo 2's 14.7 s already holds two parses) and the peak resident memory against the 11 GB `peak_rss_sum`; and a **census of the findings §3.3's condition 2 costs**: pairs refused by it, by `scoped` value and by whether `hider` was read. If it does not fit, the answer for sets is a relaxed sum per group in the map shard (a design of its own, with a `scheme` move); G-str cannot have one.

### 1.5 Amendment of 154 §6.6: matched, and seats, under relaxation

A unit of an accepted pair is not *matched* (154 step 8), so a witness in an instance that holds an `assert`, and a seat in a pattern that also holds `a == b`, would be lost. So:

- **Step 8 gains**: a post-image unit is **relaxed-matched** when it is the post unit of an accepted pair. Step 9 reads "matched or relaxed-matched".
- **Step 10 gains**: with `Relax`, the walk notes, for a seat in a unit that has a `RelaxedUnit`, also `(c, k, relaxed, off')`, `off'` the offset in `stream'`. The step-4 walk is given the watch list and returns its watched records with such seats. A post-image seat in a relaxed-matched unit joins the step-4 records with the same `(c, k, relaxed, off')`; their `specs` are the before-set, as the map shard's are for a matched unit.
- **Why it holds.** A write of 154 step 3 (the declaration field of a resolved name) and a seat (the name of a dependent name node) are never inside a site's payload: a set site replaces a found set, a string site a literal's row. By §1.1 equal `stream'` are equal trees outside the sites, so the bytes at a witness and at `off'` are alike in both images and 154's argument applies word for word. The step-4 walk is the trusted walk, and its strict digests are checked against the pre shard's first.
- Cover (154 §6.7) is not amended: it compares homes by strict digest, so a G-dep token in a header whose pattern differs at a set site from observer to observer is **residue** there. It may use `pattern` (§1.3), never `relaxed`, which holds the observer's rows; that is a later change with its own review (ruling on O4).

## 2. G-dep: a qualifier added to a dependent name

### 2.1 The declared form

```
Declared := … tokens: list<Token>           154 §5.1, version 4
            qualified: list<QToken>         version 5: written exactly when not empty
QToken := file: bytes, lo: uv, hi: uv       as Token: [lo, hi) of the post-image is the name's identifier
          qlo:  uv                          qlo < lo: [qlo, lo) is the qualifier as written, `::` included
          name: bytes                       the bytes [lo, hi): one plain identifier
          ns:   KeyId                       the namespace the qualifier denotes, in the pre-image's key space
```

Reader's checks, after 154's nine: 10. the checks of a `Token` on `file`, `lo`, `hi`, `name`; `qlo is not below lo`; 11. `qualified` is strictly ascending by `(file, qlo)` and no `QToken` shares a byte of `[qlo, hi)` with another or with a `Token`; 12. **`qualified without a namespace rule`**; 13. `a version 5 container without a qualified token`. `qualified` is not part of `rules_id`. JSON: a member `qualified` after `tokens`.

A new piece, `qualified = 5: (text: bytes, ns: KeyId)`: `text` lexes as `[::] identifier (:: identifier)* :: identifier`. It carries no spelled obligation. It replaces the whole name as written (09 R12), so its span is a replacement of `name` by `text`. Its landings give the `QToken`s as 154 §5.2 derives `Token`s. `slip declare` line for the tree form: `qualified <ns> :: <name> @ <path>:<line>:<column>`.

### 2.2 The walk's rule (post-image only)

For a walk given a `qualified` list that is not empty:

1. **Declared entries.** An entry with no referent and the flag `DEPENDENT` whose name range is `(T.file, T.lo, T.hi)` **and whose qualified name begins at `T.qlo`** (`WrittenRefs::qualified_lo`) is declared for `T`. Its pattern nodes are declared nodes (154 §1.7 step 2).
2. **Admission.** A declared node `e` is admitted when all hold: (a) it is an `UnresolvedLookupExpr`, not the template template parameter form; (b) its ADL bit is clear; (c) its qualifier (`expr_nns`) is present and every level is the global namespace, a namespace or a namespace alias; (d) the reference to the namespace it denotes, written as `spec/digest.md` §3.4 "Named to find members" writes it for this node's found set, is `Ref::unit(k)` with `k == T.ns` (never `Ref::views`); (e) its name is the identifier `T.name`; (f) its found set is not empty; (g) the entry's set (Kiln §18.12) is present, closed, `how` `Qualified`, and its elements are, as entities, the node's set.
3. **Writing.** An admitted node is written, wherever a unit holds it itself (154 §1.7 step 3), **as the unqualified name it was**: ADL bit set, qualifier absent (nothing of it reaches the fact list), then the name, the found set and the arguments as today. A declared node that is not admitted is written as today, and the entry counts it in `rejected` with the first failing letter.
4. **Under `Relax` an admitted node is a set site with `keep` (MF1).** Its candidate gets the byte `1`, its payload digest is of the set as step 3 writes it, its rows are its entry's (§3.2). In the pre-image the same place is an unqualified name subject to argument-dependent lookup: a set site by §3.1. Step 2r requires the two payloads **equal** at a `keep` site, and `sel` compares the rows. A pre-image candidate that is not a site there (byte `0`) makes `stream'` differ.

So the pair is equal, strictly or relaxed, exactly when the pre-image had at that node an unqualified ADL name of that identifier with the same found set under the rules and the same arguments (condition (ii)); condition (i) is 2 (c) and (d). A pattern that also holds `a == b` or an `assert` is compared by §1.2 with this site among the others.

### 2.3 Per instantiation, and the run (amendment of 154 §6.2, §5.5)

- **Vouching is 154's, unchanged**: an entry declared for a `QToken` is outcome-only, not instantiated, vouched or covered by 154 §6.3, §6.6 (with §1.5) and §6.7, reading "the token's `was`" as `T.name`. The watch list gains the `name` of every `QToken`. An entry with `rejected > 0` is **`rejected`**: never vouched, never covered, covers nothing.
- **The row obligation** for a `QToken`: a row with an entity **passes** iff its `how` is `Qualified` and `Ast::spec_origin(row)` is an element of the entry's set. A failed row is recorded as 154's is, and the run is not verified.
- **Two-sided where the pair is relaxed.** `sel` at the `keep` site holds, for both images, each specialisation and the entity it selected: a pre-image row that selected a function outside the set, or a row on one side only, is a `changed` finding. Where the strict digests are equal there is no step-4 parse, and 154's vouching alone decides.
- **Seen.** In an observer a `QToken` is *seen* if any entry of the table has its name range. A `QToken` no observer sees is **`unseen`** and the run is not verified (as `spec/verify.md` §10.3). One whose entry has a referent is **`resolved`** (below).
- **`adl_closed` (N1).** Every `QToken` with an admitted node is a note of the report, `adl_closed <file>:<line> <name>` (at most 100, then a count; all in the JSON): the edit closes argument-dependent lookup at that call for instantiations no observer of the run makes (a user's hidden-friend customisation is no longer found; checked with clang). The run's verdict says nothing of them, and this is why the gate stays on G-dep.
- `token_use` gains `qualified: list<TokenSeen>`, as `tokens`, each `EntrySeen` with `rejected: uv` and `why: uv`. The verdict over the run is 154's: `verified` only when every token of either kind is vouched or covered wherever it is read.

### 2.4 Soundness, and what is refused

| The plan | Result |
|---|---|
| qualifies with another namespace (`other::cast`), or one that re-exports (`using llvm::cast;`: the set is equal) | 2 (d): the key is `other`'s; `rejected`, the pattern differs |
| declares a `ns` that is not the qualifier's; qualifies with a type or a dependent scope | 2 (d); 2 (c) or another node kind |
| the qualified lookup finds fewer, more or other declarations (a set that shrinks) | strict: the set is written in full. Relaxed: a `keep` site's payloads must be equal; §3.3 never applies to it |
| the pre-image name was already qualified, parenthesised, or bound a member | the pre-image has no ADL bit or another node there: the pattern differs |
| an instantiation selected, by ADL, a function outside the set (clang: `pre(other::Y{})` selects `other::cast`, `post` selects `llvm::cast`) | a unit that writes the call differs. Where none does: `sel` differs if the pair is relaxed; else no witness, outcome-only, residue. If the call fails where that is tolerated: `row_vanished` |
| declares a token at a name that is not dependent, or that nobody parses | declares nothing (the reference's digest decides); `unseen` |

**The verifier does not rely on 09's R9**: a split set is a set that differs, a lost ADL callee a unit or a row that differs, or residue. What it does not show: an instantiation no observer makes (`adl_closed`).

**Refused in version 1**, each loud:

- **`resolved` (S5).** When the qualified name finds one non-template function, the front end builds a resolved reference, not an unresolved name (clang does, checked by the reviewer; KG4 asks Kiln). The pre-image's unqualified ADL name and the post-image's resolved one always differ: a `changed` finding, the token reported `resolved`, counted. The planner must refuse such a site (`refuse(dependent)`). Admitting it needs a second mapped form (a resolved callee of a call with a dependent argument written as the one-element ADL set) and a rule for rows the post-image no longer has (every pre-image row selects that function). V2b's stage 0 counts the sites on LLVM; the rule is a follow-up if the count says so.
- A name whose pre-image form was not subject to ADL (`(f)<T>(v)`, `&f<T>`); an operator-function-id or a `template` keyword after the qualifier; a name in a macro body or made by a paste.

## 3. G-pat: a definition-context set that differs

### 3.1 Set sites

A set candidate (§1.1) is a **set site** when all hold:

- it is (a) the found set of an `UnresolvedLookupExpr` (not the template template parameter form) whose ADL bit is set and which has no qualifier, or its `Found` entry; or (b) an expression's `oper_lookups` (`by_expr`, a fold's is one site), or its `Oper` entry; or it is a node admitted by §2.2;
- the node is a pattern node of exactly one entry (`PatternNode::Expr(e)`; for (b) `PatternNode::Oper(e, slot)`, one entry per slot, all taken); each entry has the flag `DEPENDENT`, no referent, and a found set (Kiln §18.12) whose elements are, as entities, the set the walk would write, with the flag `ADL` (for an admitted node: 2 (g) instead);
- **it is not inside the requires-clause of a lambda, and not inside an unevaluated operand in the body of a generic lambda (S6)**: Kiln records no row there (154 §0.3), so a selection there would be compared by nothing. These stay strict until KG3;
- every element and every row can be written determinately (§3.2).

Outside the payload every byte of the node is strict: its tag, the ADL bit, the name or the operator, that no qualifier is there, the explicit arguments, the operands, the presence bit of an operator's set. A closed set (`N::f(t)`, `(f)(t)`) that no token declares, a member lookup, a node Kiln did not join, a set inside a key, a type digest, a candidate stream or a constant are never sites.

`elems` of a site: its elements' references as the walk writes them, each with `scoped`, from the namespace `N` the entity is a member of (through classes and inline namespaces) and the rules of `Relax.rules` **used in this observer** (the step-1 walk decides when it ends, by its own use counts, and also carries `moved_keys` — the mapped keys of entities that genuinely moved into a destination namespace in step 1 — to step 4; the step-4 walk is given the used rules, `moved_keys`, and the run's file ownership):
- `2` when the site's context moved (WP-189 FR2 MF2: the outermost template or class enclosing the site below a namespace, or that namespace, has a key in `moved_keys`), and (in post) `N` is a destination (`matched`) namespace of a used rule, or nested in one (covering both movers and existing destination members), or (in pre) `N` is a source (`produced`) namespace of a used rule, or nested in one, **and** the entity is owned (not read-only) in pre **and** actually moved into a destination namespace in post (`moved_keys`);
- `4` for the same entities at a site whose context did not move (a stayer, WA-S);
- `3` when the entity is a non-moving member of a source namespace (read-only dependency member, or owned-but-pinned/unmoved — WP-189 FR1 MF1 / WA1, FR2 MF1 / WA-H), or a destination member present in pre;
- else `1` when the entity is a member of a namespace that encloses a rule's namespace (the global namespace always does);
- else `0`.

`hider` of a site: at the end of this image's translation unit, a namespace a used rule matches or produces, or one nested in it, has a member with the site's name (the identifier, or the operator's name), **and that namespace is on the site's lexical chain**: it encloses the site, and the member is declared before the site in this image (coordinator's ruling on revision 2). A using-directive or using-declaration on the chain between the site and that namespace makes `hider` false (fail closed), and so does a site whose chain the walk cannot name.

### 3.2 The selections: `sel`

`sel` is a count of the unit's set sites, then per site, in order: a count, then the rows of its entries (Kiln §18.9, all of them, of every specialisation), each written into a scratch stream that touches nothing of the unit, each length-prefixed, sorted by their bytes, duplicates removed:

```
row := ref(spec)                            as `write_ref` writes a reference from this unit, under the walk's rules
       uv slot                              `PatternNode` slot (`0` for `Expr` or `Oper(_, 0)`, `1` for `Oper(_, 1)`; SF3)
       uv kind                              1 an entity; 2 `SPEC_BUILTIN`; 3 none (`UNRESOLVED`, or no entity)
       ref(entity)                          kind 1 only; through `Ast::strip_shadow` and `Walk::entity` (154 §6.6 step 1)
       uv flags                             bit 0 `REWRITTEN`, bit 1 `REVERSED`
```

`how`, `found`, `adl` and `udir` are not written: a callee that ordinary lookup found before and only ADL (or a qualifier) finds now is the same selection. `rows` of a site is the number of its rows of kind 1 or 2. Equal `sel` says: at every set site, the two images have rows for the same specialisations and slots, selecting the same entity (or both a built-in, or both nothing).

### 3.3 The rule, the witness, residue

A set site whose payloads differ (never a `keep` site) is accepted by step 2r when:

1. **a namespace rule is used in this observer**: its count in this job's `rule_use` is above 0 (MF2; an unused rule still "cannot make a comparison equal", `spec/verify.md` §9.2);
2. **every element that is in one image's `elems` and not in the other's has a key that is not in `created`, and `scoped` 5 gained (in the post-image only), or `scoped` 1 with `hider` true in the image that lacks it and `clear` true in the image that has it** (the hiding case: the name is also declared in a matched or produced namespace, so the chain stopped there; and the image that has the element reached it plainly, with no hider and no using on its chain, so the hider alone made the difference: WP-189 FR5, WA-fr5-u, a `using ::f;` moved in front of the template past a hider both images keep; and none of the hider's declarations is in the set of the image that has it, which may reach the hider by a path the chain does not show, a using in the global namespace: WP-189 FR6, re-check e WE1, N-E1). A mover has `scoped` 2 at a site whose context moved; an existing function of the destination has `scoped` 5 there (post-image; WP-189 FR4); a `scoped` 2 element the pre-image has and the post-image lacks (a **lost mover**: it is in the post-image, but declared after the template instead of before), or one the post-image has and the pre-image lacks (a **gained mover**: declared before the template instead of after, or added; FR4, the mirror), passes only by the main-file exemption below (WP-189 FR3, FR4: an instantiation outside the run with an argument that converts to its parameter type and has no associated namespace in the destination loses or gains it); at a stayer they have `scoped` 4 and do not pass (WP-189 FR2 MF2 / WA-S). In the closed world every `scoped` 2, 3 and 4 element passes, lost or gained, at any site: no instantiation is outside the run (WP-730; `spec/verify.md` §1.1, §4 step 2r). What follows is the open world's rule. A non-moving member of the source namespace (read-only dependency member or owned-but-pinned/unmoved member) has `scoped` 3 and never passes by `hider` (WP-189 FR2 MF1 / WA-H: a hider stops ordinary lookup, not ADL or a conversion to a parameter type outside the run, so `spec/verify.md` §8 "not inside this limit" holds); the main-file exemption (`spec/verify.md` §4 step 2r; WP-189 FR2 MF3, FR3) is its only way through, and a lost mover's: a member the pre-image's set held and the post-image's lacks (or a gained mover) passes at a site written in the observer's main file itself (`RelaxedSite::main`), because every instantiation of a template defined there is in that translation unit and `sel` compares them all; a gained non-moving member, or one at a site in any inclusion (a header, or the same `.cpp` included by another observer, which sees it in an inclusion and refuses it there), does not. The exemption is granted only when Kiln's facts say no other translation unit can include or import the main file (WP-189 FR4, re-check c WA-c1/WA-c2): not a header or header-unit compile, not a precompile, PCH emit or module-file write, not a module interface unit or partition, and a source extension (`.cpp .cc .cxx .c++ .cp .C`) on the path given and on the real path; fail closed otherwise. An element of a namespace that only encloses them, the global one included, passes in the hiding case alone: one that an edited include newly shows is a real change of the definition-context set for every instantiation, and the pair is `changed`. So is a new entity (`created`) and an entity of an unrelated namespace (`scoped` 0).

The witness is **per changed site and over the run** (MF3, S1). `slip_verify::run` groups the accepted entries by `pattern` (the non-site bytes and both images' set payloads; no rows in it, so every observer of one header pattern has the same); for each `(pattern, index)` in `changed`: **witnessed** if some observer has `rows >= 1` there, else **unwitnessed**. An unwitnessed site is a residue entry of category `dependent`, reason `pattern_unwitnessed` (key, file, name, index): the run is `verified_with_residue`, and 154's `--allow-residue` applies (MF4). In one observer a changed site with no row is 154's "not instantiated here"; another observer's row at the same `(pattern, index)` covers it. Every distinct accepted pattern key also emits a per-key **`pattern_accepted`** note (SF4: all keys in JSON `"patterns"."notes"`, up to 100 lines in text) so outside-run destination-overload exposure is visible per key (not labeled `adl_closed`, which belongs to G-dep `QToken`s).

```
"patterns": { "accepted": <n keys>, "pairs": <n>, "sites": <n>,
              "notes": [ { "key", "file", "name", "observers", "sites" }, … ],
              "unwitnessed": [ { "key", "file", "name", "index" }, … ] }
pattern differences accepted <n> in <n> observers, sites <n>, unwitnessed <n>
note: pattern_accepted: <name> @ <file> (<n> observer(s), <n> site(s))
```

### 3.4 Soundness

- **What is given up.** A unit's digest held its definition-context set. That set decides nothing by itself: it is an input of overload resolution in each instantiation. G-pat replaces "the input is equal" by "the result is equal wherever an observer has one, and the input differs only by what the migration moved or exposed".
- **Every unit that writes a selection is compared as today.** `s12` (b) with a body: the post-image does not compile (`not_parsed`).
- **A selection only an outcome shows** (a `decltype` in a signature, a `noexcept`, a requirement) is what `sel` is for: the rows differ, the pair is `changed`.
- **Viability that depended on the hidden declaration.** (i) It was selected: the row names another entity now, or a built-in, or the instantiation fails. (ii) It was a candidate that lost: removing it cannot change the winner. (iii) A new candidate wins or ties: the row changes, or the call fails. (iv) The failure is tolerated (clang: `has(P{})` is 1 before and 0 after): Kiln records no row for a failed substitution (§18.13.6), so a row **vanishes or appears**, and `sel` is two-sided.
- **A changed site in a branch every instantiation discards**, beside sites that have rows: that site is unwitnessed (residue), whatever the others have.
- **A dummy rule** (`legacy::zz → acme::zz`, nothing in `zz`) and a new `N::helper(Base)` exempted by `created`: the rule is unused (1), and with a used rule the element is in `created` (2): `changed`, as without the rule.
- **A selection in an instantiation no observer has** is not shown; with no row at all the site is residue.
- **Rows keyed by a template** (a concept, an alias template: one row per distinct resolution): `sel` compares the set of resolutions; the outcome each use got is in the unit that asked.
- **Assumed of Kiln**, as 154's A0 to A2: a row's entity is what the instantiation selected; rows are a function of the program, not of instantiation order (§18.9.1); a row exists exactly when the instantiation reached the token (§18.13.6). Where the last is known not to hold, the place is not a site (§3.1).
- **An enclosing namespace's function that an edited include newly shows**: `scoped` 1, and the image that lacks it declares no such name in a rule's namespace: `changed`. A global `swap` that the destination's `swap` hides after the move: `hider` is true in the post-image, accepted, and `sel` compares every observed selection. **Non-moving source-namespace members (MF1 / WA1, FR2 WA-H)**: a read-only dependency member or an owned-but-pinned/unmoved member of the source namespace never moves, gets `scoped` 3, and is refused (`changed`) with or without a post-image hider (preventing outside-run rebinding to a global/third-namespace or destination overload, or a post-image compile failure); only the main-file exemption accepts it. **A lost mover at a moved context (FR3, `reorder_mover`)**: `scoped` 2 in the pre-image, refused outside the main file. **A gained mover at a moved context (FR4, `fr4_gained_mover`)**: `scoped` 2 in the post-image, refused outside the main file; `spec/verify.md` §8's `pattern_accepted` limit covers gained elements the edit did not create (`scoped` 5) only. **The main-file exemption (FR2 MF3, FR3, FR4)**: granted only for a main file no other unit can include or import (above); its residual limit is a translation unit outside the database that `#include`s the `.cpp` file (`spec/verify.md` §8). **A stayer that loses a mover (FR2 WA-S)**: the mover is `scoped` 4 and the pair is refused: `T = int` with `f(M)` reached by converting `int` to `M` gets no ADL into the destination. **Limit of condition 2 (`pattern_accepted`, WA2)**: an existing function *of the destination* newly shown has `scoped` 5 (FR4; 2 before) and is accepted with a witness for the others and a per-key `pattern_accepted` note; `hider` reads the site's lexical chain, not the whole translation unit (coordinator's ruling), so a name declared in a rule's namespace that is not on the chain does not make the case a hiding one: `name-in-destination-off-chain` is a test (`changed`), and a mutation reads `hider` over the whole translation unit.
- **History: retired at Kiln pin `fba458ceb`** (`docs/wp/WP-189.md`, "Retired at pin fba458ceb"; this bullet no longer describes Slip). **Option A (`constraint_spine`) boundary (N2, N3)**: by `[temp.constr.normal]/1`, the normal form of `(E)` is the normal form of `E` (parentheses do not make a conjunction atomic); Option A stops at `ParenExpr` as a conservative syntactic boundary, while `!`, calls, casts, and fold expressions `(T::v && ...)` genuinely enter atomic constraints (folds stay strict for pre-P2963 soundness too, N2).

## 4. G-str: an edited argument that is also stringised

### 4.1 What happens

`assert(isa<X>(v))` and `EXPECT_EQ(a, b)` substitute the argument and also pass `#arg`. The literal's bytes and its type `const char[N]` are in the holder's stream. `[cpp.stringize]` (checked with clang): the string is the spellings of the argument's tokens **as collected for that expansion**, one space where there was white space, `"` and `\` escaped inside literals; an argument forwarded through another macro arrives pre-expanded.

### 4.2 Spans, claims and string sites

**Spans.** `Overlay` version 2 gives each file the applied edits, one span per landed edit, **the edit's own ranges, never a minimised diff** (a multi-piece edit produces one span covering all its pieces and is therefore never markable):

```
OverlayFile := path, pre, post                as today
               spans: list<Span>              strictly ascending and disjoint in both coordinates
Span := pre_lo, pre_hi, post_lo, post_hi: uv  pre_lo <= pre_hi, post_lo <= post_hi
```

The trusted base **checks them against the bytes** when it loads the overlay: outside the spans the pre and the post content are equal, gap by gap, and the sizes agree. Else `unverifiable`, reason `overlay: spans do not match the contents`. A version 1 overlay and the tree form have no span, and G-str does nothing (fails closed; a declared span list for trees is later work).

**A markable edit** is a span with a **non-empty pre range** whose post range is exactly the range of one claim, and no second claim at that range:

- kind 1 (M4-V3): a spelled obligation `[lo, hi)` with key `K`; payload `uv 1, K`;
- kind 2 and 3 (turned on by M4-V2b): a `Token` `[lo, hi)`, payload `uv 2, was, now`; a `QToken` `[qlo, hi)`, payload `uv 3, ns, name`.

`Relax.edits` is the list of them, empty without a namespace rule. A walk reads the pre range in the pre-image and the post range in the post-image. An insertion, a deletion, an edit of several pieces or with a literal piece is not markable.

**The claim holds in an observer** when it holds in both of its parses (S3): *post*, the obligation is in this parse's `held` (`spec/verify.md` §10.2), or the token is read here (a `QToken`'s entries with `rejected` 0); *pre*, the step-4 parse has a written reference whose range as written, qualifier included, is **exactly** the pre range, and whose referent's key is `K` (kind 1), or a `DEPENDENT` entry with no referent whose name range is the pre range and whose identifier is `was` or `name` (kinds 2, 3). Notice that the exact-range check is **one-sided**: on the pre range, the bytes are strictly one name on token boundaries denoting `K`; on the post range, §10.2's `held` is answered by every recorded name ending at `hi` (`lo >= post_lo && hi == post_hi`), so the post range may hold extra tokens before the name (e.g., `(acme::f)` or `0 + acme::f`)—the marked bytes are the edit's own text, and any semantic change those extra tokens introduce in the substituted copy is caught by `stream'` equality.

**A string site** is a `StringLiteral` candidate with all of:

1. It is the operand, through parentheses only, of an array-to-pointer decay written in the same stream. A literal whose array is read (`sizeof`, a deduced bound, an initialised array, a constant evaluation, a template argument) is strict, as `spec/digest.md` §9 rules for a name-derived string. (A typed test's `EXPECT_EQ` in a template has no decay in the pattern, so its string is strict there: a known cost, review N2.)
2. Its kind is ordinary; following zero or more plain `Origin::Arg` hops (each with `ParamUse::Plain` and not `REGROUPED`, cycle- and depth-bounded) from `loc` reaches `Origin::Made { exp: Some(e), kind: Stringize }` at `made_loc` (reaching real gtest `EXPECT_EQ` / `EXPECT_TRUE` whose `#arg` passes through `GTEST_ASSERT_` / `GTEST_TEST_BOOLEAN_` / `GTEST_NONFATAL_FAILURE_` / `GTEST_MESSAGE_`, as well as `__VA_ARGS__` hops, while keeping middle-macro `##` pasting—including placemarker pastes via `ParamUse::PasteOperand`—and middle-macro `#` re-stringising strict); `made(made_loc)` has `arg` and is not `va_opt` or `invalid`; `e` is not `REGROUPED`.
3. **One token.** `end_loc` is absent or equal to `loc`, and the literal's bytes are the decoded text of that made token (`made_text(made_loc)`). (A concatenation `"x" #e` or `#e ""` fails here: KG1.)
4. **Alignment.** With `t_1 … t_n` the tokens of `args(e)[arg]` (`n >= 1`) and `sp_j` the bytes at each one's spelling location, the literal's bytes are exactly `sp_1 s_2 sp_2 … s_n sp_n`, each `s_j` empty or one space (no token begins with a space, so the reading is unique).
5. **Edited tokens.** `t_j` is edited by markable edit `m` when its spelling location is in a file with `m`'s subject path, not re-encoded on load, and its bytes lie inside `m`'s range of this image. A maximal run of consecutive tokens edited by one `m` is a **marked run** only if its first token begins at the range's `lo` and its last ends at its `hi`; a run that does not makes the literal strict. At least one marked run.

After the byte `2`, the marked content: the literal's kind and element type (no bound), a count, then in order `uv 0, uv length, bytes` for each maximal unmarked byte stretch outside marked runs (every unmarked token's spelling together with every separator `s_j` not strictly inside a marked run—between unmarked tokens, immediately before or after a marked run, and between two adjacent marked runs) and `uv 1, uv length, payload` for each marked run. Only separators `s_j` strictly inside one marked run are absorbed into the marker. `marks` is the claims of the markers.

### 4.3 The rule and the report

A string site whose payloads differ passes step 2r when the declaration has a namespace rule, the two sites' `marks` are equal, and **every claim in them holds in this observer** (§4.2). Otherwise the pair is `changed`. Each accepted pair with `strings > 0` is a **note** `strings_changed` (key, file, name, count), in the shard and the report (`markers` sums each key's greatest observed `strings` count—i.e., changed string sites/literals rather than individual markers within one literal; a literal with two markers counts as `1`):

```
"strings": { "changed": <n keys>, "markers": <n> }
note: stringised argument changed <file> <name> (<n>)     at most 100, then `…: <n> more`
```

Under `--strict-strings` each such pair is a finding of kind `strings_changed`, ranked with `names_changed`.

### 4.4 Soundness

| Case | Result |
|---|---|
| a string change outside an applied edit range | the token is in no marked run; its bytes are in the marked content; `relaxed` differs |
| a span wider than the name, or one that swallows other tokens (`CHECK(legacy::f && legacy::g)` → `CHECK(acme::f)` with `sizeof(x)` equal) | the pre range is not exactly one reference with key `K`: the claim does not hold; `changed`. Declared as two spans, the deletion is not markable and its tokens are unmarked content of the pre-image |
| white space | every separator `s_j` outside a marked run (between unmarked tokens, before or after a marked run, or between two adjacent marked runs) is written into unmarked content, so an unexplained space, comment, newline, or removed space beside a marked run (including via an adjacent non-markable edit or insertion span) makes `relaxed` differ. Only separators strictly inside one marked run are absorbed into the marker; absorbing those inner separators is sound because each comes either from bytes inside that side's markable span (the edit's own bytes, whose semantics as code are checked by `stream'` and the dual-parse claim) or from macro-body bytes between two parameter substitutions (outside every span, so byte-identical on both sides by the overlay span guard) |
| an argument stringised and never substituted (`#define NAME(x) #x`) | no reference answers the claim in either parse here: `changed` |
| stringised in one holder, substituted in another | the claim holds; the string's holder gets the note |
| nested stringising | the outer literal's argument token is a made token: never edited, written by its bytes; `changed`. The inner literal, if the program keeps it, is its own site |
| double expansion (`__STRING`, `TOSTRING(x)` → `TOSTRING2(x)` → `#x`) | the inner argument's tokens are the pre-expanded tokens, each spelled in the file or a macro body, so 5 applies. A macro name expanded on the way arrives as its body's tokens |
| the marker | carries the claim: two edits cannot stand for one another, and a string is not accepted as naming `K` where the same bytes, as code, denote something else in either image |
| the length is observed (`sizeof(#x)`, a deduced bound), or a pointer constant names the string | condition 1 fails, or the value is written by content elsewhere: `changed` |
| an inserted or removed token | not markable (the ruling on O7: insertions stay refused) |
| fail-closed shapes (accepted cost: a `changed` finding) | a span on `legacy::g` inside `::legacy::g` (the whole written range includes the leading `::`; spanning `::legacy::g` is accepted); a span covering a full template-id `legacy::f<int>` (the written reference covers only `legacy::f`; spanning `legacy::f` is accepted); a requalified macro body forwarded through `XSTR` (the edited tokens live on a `#define` directive line, where no written-reference file range is produced); nested macro arguments such as `ASSERT(F(legacy::f)())` (the pre-image claim does not hold in step 4; strict verification still verifies the edit outside strings); a line splice directly before a token such as `acme::T \\\nacme::C` (Kiln locates the token at the backslash, as clang does, so the token counts as partly covered; indentation after the splice aligns normally) |

What it shows: outside the names the run respelled, the string is what it was; inside, the old bytes named `K` and the new bytes name `K`, as code, in this observer. What it does not: that a program which **reads** the string (a test matching a failure message, a registry keyed by `#x`) behaves as before. That is the note, and `--strict-strings`.

## 5. Interactions

### 5.1 A run without a namespace rule is not weakened

| Gap | Enforced by |
|---|---|
| G-dep | the reader of `Declared` refuses `qualified` without a namespace rule (check 12): no walk is given such a list |
| G-pat | `Relax` exists only with a namespace rule; step 2r accepts a set site only with a rule used in this observer; the fold refuses a shard with `changed` otherwise (§1.3) |
| G-str | Lifted for any claimed edit (WP-285, O6): `Relax.edits` holds the overlay's markable spans whatever the rules; without a namespace rule each mark must be exactly the name on both sides (a failed attempt is decided by step 3 whatever the rules, WP-289), and the observer is accepted by outcome with `strings_changed`, never strict (`spec/verify.md` §4.4, §7.4) |

With `Relax` off and no `QToken`, no byte, record or section differs from today (an `inert.rs` test per gap, as 154 §7). Ruling on O6: the three G-str checks may later be lifted for a rename (08's `spell`); G-dep's (N1) and G-pat's never.

### 5.2 The packages around it

- **154 stage 1** (the walk): §2.2 is one more branch at the name writer; §3 reads the same join and rows. **Stage 2** (formats): `DECL` 5, the piece `qualified`, `token_use.qualified`. **Stage 3** (verify): §1.5, §2.3. **Stage 4** is not touched. Stage 1 builds no operator join (Kiln §18.13.7); §7 says who does.
- **WP-156** (operand units): an operand unit is a unit like any other; it gives a witness to uses 154 calls outcome-only. A literal in an operand is not passed on (§4.2 condition 1).
- **WP-143** (alternates): a key with an alternate is never relaxed. The units that have alternates are using-directives and namespace aliases, which hold no candidate.
- **WP-112** (names): independent. An `assert` holder has a names note and a strings note.
- **08 §9** (the holed digest): the same shape with another purpose. The two must be **one implementation of "a unit's bytes with places replaced"**; whoever builds second reuses `stream'`. The domains stay apart.
- **`scheme`** (`spec/digest.md` §11) stays 3 (review N3). `DECL` 5, `OVLY` 2 and the shard sections are format versions of their own.

## 6. Cases

Pairs are `crates/slip_digest/tests/rules/gaps/<gap>/<name>/` with a pre and a post tree, the declaration and the expected lines, run by the pair runner with the verify job's functions.

### 6.1 G-dep

| Pair | Expect |
|---|---|
| `cast-qualified`, `global-colons`, `through-alias` (`namespace L = llvm`) | equal (strict), vouched, note `adl_closed` |
| `two-views` (stayer code names a mover: `acme::make<T>(v)`, `ns` the old namespace) | equal |
| `in-decltype-signature` (a trailing return type; strict digests equal) | outcome-only, residue |
| `not-instantiated-covered` (two observers, one instantiates) | equal, covered |
| `beside-operator` (the pattern also has `a == b` whose set grows) | accepted: the `keep` site's payloads equal, the operator's site by §3.3; vouched through §1.5 |
| `in-assert` (the token inside `assert` in a template) | accepted: `keep` site equal, string site marked with claim kind 3; note `strings_changed` |
| `beside-operator-set-shrinks` (as above, and the qualified set lost an overload) | finding `changed` (`keep` payloads) |
| `other-namespace`, `reexport-namespace`, `wrong-ns-key` | finding `changed`, `rejected` (d) |
| `set-shrinks` (an overload visible through an outer directive) | finding `changed` |
| `adl-lost-body` | finding `derived_changed` |
| `adl-lost-signature-relaxed` (the pattern also differs at an operator) | finding `changed` (`sel` at the `keep` site) |
| `adl-lost-signature` (strict digests equal) | outcome-only, never `verified` |
| `already-qualified`, `parenthesised` | finding `changed` |
| `resolved-one-function` (`one(t)` → `llvm::one(t)`, one non-template `one`) | finding `changed`, token `resolved` |
| `nobody-parses` | not verified, `unseen` |
| `no-namespace-rule` | the declaration is refused |

Mutations to kill: 2 (b) dropped; 2 (c) accepting a type level; 2 (d) accepting `Ref::views`, or comparing with the node's own key; 2 (f) or (g) dropped; step 1 without the `qlo` test; step 3 writing the qualifier or not setting the bit; a `keep` site accepted by §3.3; a `keep` site written with byte `0`; the row obligation accepting `Adl`; `unseen` folded as `unused`; check 12 removed; `rejected` entries vouched; `adl_closed` not reported.

### 6.2 G-pat

| Pair | Expect |
|---|---|
| `s12-a` (the operand's operator found by ADL either way) | accepted, witnessed |
| `s12-b-body`; `s12-b-requires` (`has<T>`: the row vanishes) | post-image does not parse; finding `changed` (`sel`) |
| `call-set-grows` (`swap(a, b)`, the destination declares `swap`) | accepted |
| `stayer-loses-mover` (a dependency's template, an owned operator before it) | finding `changed` (WP-189 FR2 MF2: the stayer's context does not move, `scoped` 4) |
| `selection-changes-signature`; `selection-changes-body` | finding `changed`; `derived_changed` and `changed` |
| `builtin-to-user`, `rewritten-flag` | finding |
| `fold-operator`, `generic-lambda-in-function`, `fact-list-empty-to-nonempty` | accepted |
| `never-instantiated` | accepted, residue `pattern_unwitnessed`; `verified_with_residue` |
| `covered-by-other-observer` (a header pattern, one of two observers instantiates) | accepted, witnessed over the run |
| `three-sites-middle-discarded` (only site 2 changed, in a discarded branch; 1 and 3 have rows) | residue for site 2 |
| `dummy-rule-created-helper` (unused rule, new `N::helper(Base)` in `created`) | finding `changed` |
| `used-rule-created-helper`; `used-rule-unrelated-namespace` | finding `changed` (condition 2) |
| `edited-include-shows-global` (a used rule; an added include shows an existing `::helper(Base)`; no `helper` in a rule's namespace), and the same in an enclosing `outer::` | finding `changed` |
| `global-hidden-by-destination` (`::swap` in the set before; `acme::swap` hides it after) | accepted (`hider`) |
| `name-in-destination-off-chain` (`acme::f` exists, but the site's chain does not pass through `acme`; `::f` newly in the set) | `changed` |
| `non-moving-member-behind-hider` (WP-189 FR2 MF1: `w_hide`, read-only and pinned, inline namespace, `operator<<`, two views) | `changed` |
| `main-file-pattern-loses-read-only-operator` (FR2 MF3, probe R1: `w == 0`, read-only `legacy::operator==`); the same in a header; the `.cpp` included by a second observer | accepted (`main_file`); `changed`; `changed` in the including observer |
| `reorder-lost-mover` (WP-189 FR3: the template moves, the owned mover is declared after it instead of before); in a header; in a `.cpp` the main file includes | accepted (`main_file`); `changed`; `changed` |
| `gained-mover` (WP-189 FR4: the owned mover is declared before the template instead of after); in a header; in a `.cpp` the main file includes | accepted (`main_file`); `changed`; `changed` |
| `main-file-not-private` (WP-189 FR4: the reorder or a lost read-only member in a main file that is a header, a header compiled `-x c++-header`/`-x c++`, a PCH, a symbolic link to a header, a module interface or partition) | `changed` |
| `closed-set-differs` (`N::f(t)`), `name-becomes-variable`, `other-byte-differs` | finding `changed` |
| `two-units-one-key`; `no-namespace-rule` | finding |
| `lambda-requires` and `generic-lambda-unevaluated` (S6) | not a site: finding `changed`; pinned so a Kiln row turns it |
| `count-is-not-a-site-byte` (a strict set of one element against a site) | `relaxed` differ |

Mutations: a closed set taken as a site; the entry's-set check dropped; `sel` without `kind`, `flags` or `spec`, or with the first specialisation only; `how` written (kills `s12-a`); the `list'` trigger left strict; condition 1 read from the declaration and not from `rule_use`; condition 2 without `created`, or with `scoped` 0 read as passing; the reading of revision 1 (`scoped` 1 passing without `hider`), killed by `edited-include-shows-global`; `hider` read from the image that has the element; the witness per unit, or per observer; `pattern` holding `sel`; the site byte dropped; a part not length-prefixed; multiplicity two accepted; S6's exclusion dropped; `Relax` moving a strict digest.

### 6.3 G-str

| Pair | Expect |
|---|---|
| `assert-requalified`; `expect-eq-both` (two literals) | accepted, note; markers 2 |
| `double-expansion` | accepted |
| `outside-range` (a second, unclaimed edit in the argument) | finding `changed` |
| `never-substituted` | finding `changed` |
| `check-sizeof-swallow` (S3's pair, as one span and as two) | finding `changed`, both |
| `pre-range-other-entity` (the old bytes named another `K`) | finding `changed` |
| `spans-lie` (a span that hides a changed byte) | `unverifiable`, the guard |
| `nested-stringise`, `concatenated` (KG1), `sizeof-literal`, `constexpr-pointer` | finding |
| `obligation-fails` (the new bytes denote another entity) | not verified, and `changed` |
| `strict-strings` | finding `strings_changed` |
| `tree-form`, `no-namespace-rule`, `insertion` | finding `changed` |
| `whitespace-outside` | finding |
| `dependent-token-in-assert` (V2b: claim kinds 2 and 3) | accepted with the `keep` site equal; before V2b, finding |

Mutations: condition 1 dropped; condition 3 or 4 dropped; a partly covered token marked; the run-boundary test dropped; the marker without its payload; `marks` not compared; "holds" read from the post parse only, from another observer or from the run; an empty pre range markable; the pre range matched by containment and not exactly; the span guard skipped; the unmarked stretches not written; the fold's `strings` check dropped.

## 7. The cut

One digest branch merges at a time. Each package is TB with an independent review; the reviewer gets §1 to §6 and the specifications.

| Package | Does | Size | Needs | STOP |
|---|---|---|---|---|
| **M4-V2a-0**, the relaxed-pair core | §1.1 to §1.4, §5.1: candidates and site bytes, `RelaxedUnit`, step 2r, the shard section, the fold's checks, the step-4 recording. No site kind is on in `slip verify`; its pairs drive the splice with a test-only site predicate | S–M | the base only (this note reviewed) | a strict digest that moves with `Relax`; the one-to-one argument of §1.1 failing for a node kind |
| **M4-V3**, G-str | §4; `OVLY` 2 in `slip_model` and `slip_apply` (the reader and the guard are TB). Claim kind 1 only; kinds 2 and 3 come with V2b | M | V2a-0 | the alignment of §4.2 fails on more than a handful of `assert` literals of the corpus (KG5); a literal that passes condition 3 and is not one token |
| **M4-V2a**, G-pat | §3; **it builds the operator join** (`PatternNode::Oper`, Kiln §18.13.7) in the walk's reader of written references, as its first stage: 154 stage 1 is not widened, and the name sites can land before it | M | V2a-0; 154 stage 1 (the join and the rows reader, which waits for WP-156) | stage 0 probe: more than 1% of §3.1's candidates on the corpus are not pattern nodes of an entry (KG2); any accepted pair on a corpus run without a namespace rule |
| **M4-V2b**, G-dep | §2, §1.5, claim kinds 2 and 3 of §4.2 | M | 154 stages 1 to 3; V2a | stage 0 probe: Kiln's form of `N::f<T>(v)` is not §2.2's (KG4); `vouched` rises against 154's census for a reason other than §1.5 |

**The path to rung 1** (whose unit-test observer needs G-str) is V2a-0, then V3: neither waits for 154.

**Proposed text for 09 §17** (not edited here), in place of the entries M4-V2 and M4-V3:

```
**M4-V2a-0. The relaxed-pair core** (S–M; **TB**; **critical path**; shared #8)
- Does: `notes/m4-trusted-base-gaps.md` §1.1 to §1.4 and §5.1. No verdict changes.
- Needs: M4-VD reviewed.
**M4-V3. Stringised arguments** (M; **TB**; **critical path** for rung 1's unit-test observer; shared #8)
- Does: G-str for spelled obligations (§4 there), `OVLY` 2.
- Needs: M4-V2a-0.
**M4-V2a. Pattern found sets** (M; **TB**; **critical path**; shared #8)
- Does: G-pat (§3 there), and the operator join of Kiln §18.13.7.
- Needs: M4-V2a-0; WP-154 stage 1 on `main`.
**M4-V2b. Dependent qualification** (M; **TB**; **critical path**; shared #8)
- Does: G-dep (§2, §1.5 there); token claims in stringised arguments.
- Needs: M4-V2a; WP-154's stages 1 to 3 on `main`.
```

In §12.3's table: G-pat's unwitnessed pattern is residue, not a note; G-dep refuses the `resolved` form; wave 2 reads "then M4-V2a-0, M4-V3, and M4-V2a, M4-V2b as WP-154 lands". R9's interim `refuse(dependent)` stays for `resolved` sites after V2b.

## 8. For Kiln (drafts, in the style of 05 §3)

| Id | Request | Today (the pin, read) | Interim | Size |
|---|---|---|---|---|
| KG1 | **String pieces.** For a `StringLiteral`, the location of each string-literal token it was joined from, in order. | one `loc()`, the first token's | §4.2 condition 3: a literal that is not one made token is strict | S |
| KG2 | **The set join, stated and tested.** Every `UnresolvedLookupExpr` with ADL and every expression with an `oper_lookups` set, parsed with recording on, is a pattern node of an entry whose §18.12 set is the node's set; a CI test over the §18.8 directories. | §18.9.4 lists recording sites; the statement is not made | §3.1 checks it per candidate; a miss is strict and counted | S |
| KG3 | **Rows for the rowless shapes**: a requires-clause written on a lambda; a name in a generic lambda's body that depends only on the enclosing template's parameter. (154 "For Kiln" asks the same.) | no row | §3.1: no site there; a set that differs there is a finding | S–M |
| KG4 | **State the form** of `N::f<T>(v)` and of `N::f(t)` with dependent arguments: when it is an `UnresolvedLookupExpr` (ADL clear, `expr_nns`, a `DEPENDENT` entry with a closed set `how=Qualified`) and when a resolved reference (one non-template function, as clang). | §18.12.2 says the first for "several overloads" | stage 0 of V2b. The resolved form is **refused**: a `changed` finding, the token `resolved`; the plan must not qualify there | S |
| KG5 | **Stringised parts.** For a `Made { Stringize }` token: the argument tokens with "white space before" as the preprocessor used it. | `args(e)` tokens, no flag | §4.2 condition 4 reconstructs it and fails closed | S |

None blocks: each interim costs findings or residue, never a verdict.

## 9. Where the text lands

§1 to §5 are written as the normative text. The implementing package moves each part, unchanged in meaning, to:

| Part | To |
|---|---|
| §1.1, §3.1, §3.2, §4.2 (candidates, `stream'`, `sel`, marked content) | `spec/digest.md` §8 (sets — §1.1 landed WP-187; §3.1, §3.2, Option 2 `non_overloadable`, and Option A `constraint_spine` landed WP-189; Option 2 and Option A are history, retired at Kiln pin `fba458ceb`, `docs/wp/WP-189.md`), §9 (a stringised literal); `spec/digest-kinds.md` §4.4 rule 6 and the rows `UnresolvedLookupExpr.b`, `oper_lookups` (landed WP-187/WP-189), `StringLiteral.a` |
| §1.2, §3.3, §4.3 | `spec/verify.md` §4 (step 2r — §1.2 landed WP-187; §3.3 landed WP-189), §4.4 (notes `strings_changed`, `adl_closed`, `pattern_accepted`), §6 (kind `strings_changed`), §7.1 (`--strict-strings`, the report — `"patterns"` + `pattern_accepted` notes landed WP-189), §9.2, §9.3 (residue `pattern_unwitnessed`, `RSLT` v4 — landed WP-189) |
| §1.3, `token_use.qualified` | `spec/model.md` §8 |
| §2.1 | `spec/verify.md` §2, §2.3; `spec/edits.md` §4.2 (the piece), §6.2 |
| §2.2, §2.3, §1.5 | `spec/landed/edits/WP-154.md` §1.7, §6.2, §6.6 as amendments, then with it to `spec/digest.md` |
| §4.2 spans and the guard | `spec/edits.md` §7.1; `spec/verify.md` §5.3 |
| §3.4 (`pattern_accepted`) and §4.4 "does not show", `adl_closed` (G-dep) | `spec/verify.md` §8 |

## 10. Rulings taken, and what stays open

| Point | Ruling (coordinator, after the review) | Where |
|---|---|---|
| O1 stayers | kept, with the condition on the elements that differ | §3.3 |
| O2 strict flag or residue | residue; no flag | §3.3 |
| O3 two parses per job | measure at rung 1 (time, memory against 11 GB, and the census of condition 2's findings) | §1.4 |
| P1 the `resolved` form | refused until V2b's count | §2.4 |
| P2 enclosing namespaces | the narrow reading, for every namespace that only encloses: the hiding case alone | §3.1, §3.3 |
| P3 equal strict digests, a lost ADL callee in a signature | residue | §2.3 |
| O4 cover across observers | residue until 154 §6.7 uses `pattern` | §1.5 |
| O5 G-str in the tree form | later; fails closed | §4.2 |
| O6 the gate | may be lifted for G-str only | §5.1 |
| O7 insertions in a stringised argument | refused | §4.4 |
| O8 `partial` | dissolved: the witness is per changed site | §3.3 |

Nothing is open for the coordinator. `hider` is a test over the site's lexical chain, not the translation unit (§3.1, §3.4; coordinator's ruling on revision 2). Using-directives on the chain fail closed.
