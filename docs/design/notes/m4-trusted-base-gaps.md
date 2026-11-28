# M4 trusted base: the gaps G-dep, G-pat and G-str (WP-179, M4-VD)

The design `docs/wp/WP-179.md` asks for: three changes to what `slip verify` accepts, exact enough to cut M4-V2 and M4-V3
from. Context: `docs/design/09-namespace-migration.md` §12.3 and `docs/design/08-transform-api-v1.md` §9 (whose `requalify`,
`spell` and `identifier` edits "get no hole" and so need all three). Written on Slip `b82553a8`, Kiln read at the pin
`040bc36bf`.

**What was read and run.** Read: the files the package lists, Kiln `spec/ast.md` §18.9, §18.12, §18.13 and `spec/pp.md`
"Origin" and "Made tokens". **Nothing of Slip or Kiln was run**; every statement about what Kiln records is from its
specification and is a probe of stage 0 of the package that builds on it (§7). Run with `clang++-19 -std=c++2c`: the
language facts of §2.4, §3.4 and §4.1 (a qualifier turns argument-dependent lookup off; `s12` (a), (b) and a row that a
`requires` lets vanish; stringising of spaces, escapes and nested macros).

**WP-154 is not built.** Its design (`spec/landed/edits/WP-154.md`, below "154") is taken as it stands: `Declared.tokens`,
the join of §1.7, the witness of §6.6, cover of §6.7, the sections `token_use` and `watched_rows`. This note amends it in
two named places (§1.5, §2.3) and nowhere else.

## 0. Decided, corrected, rejected

| | |
|---|---|
| **Decided** | G-dep is a second kind of token, mapped by the post-image walk to the pre-image's form, so that condition (ii) is digest equality of the pattern and needs no pre-image fact (§2). |
| **Decided** | G-pat and G-str share one mechanism, the **relaxed pair** (§1): a second digest of a unit, computed by the verify job in both of its parses, under which a pair of units that differ is compared again. No shard's `digests` changes; `scheme` stays 3. |
| **Decided** | G-pat's "selection equal" is a comparison of Kiln's per-specialisation rows of both images, hashed into the relaxed digest (§3). It is two-sided, which 154 §6.2 names and does not build. |
| **Decided** | G-str's marker carries the claim of the edit (the spelled key, or the token), and a marked string is accepted only where that claim holds in the same observer (§4). |
| **Decided** | All three are gated on a declared namespace rule, each in the trusted base (§5.1). |
| **Corrected** | Item 2 of the package says G-pat "applies to any moved pattern". It must apply to **any unit**: a pattern that stays loses the movers from its set (an `operator==` of an owned class declared before a dependency's header template). The condition is the same and is as strong for a stayer. Narrowing to moved units is one predicate; it is open point O1. |
| **Corrected** | "The strict flag WP-154 defines": 154 defines none (its gate is residue and `--allow-residue`). This note defines `--strict-patterns` beside `--strict-names` and `--strict-strings` (§3.3). O2. |
| **Corrected** | 09's cut (V2 = G-dep and G-pat, V3 = G-str) hides that G-pat and G-str are one mechanism and G-dep another. §7 cuts three packages. |
| **Rejected** | Found sets moved out of every unit digest into a side digest (as names are, WP-112): changes every pattern's digest and `scheme`, and a run without a namespace rule would depend on a second comparison for what one digest shows today. |
| **Rejected** | Relaxed digests in the map shard: the map phase cannot know the edit ranges (G-str), and any accepted difference makes group sums differ, so the verify job parses the pre-image again anyway (`spec/verify.md` §5.2 step 4). |
| **Rejected** | A string compared by a byte diff the trusted base makes itself: a diff of `cast` and `llvm::cast` is an insertion, and the pre-image then has no token in the range. |
| **Rejected** | Accepting G-dep by row comparison alone, without 154's witness: item 1 of the package rules the witness. |

## 1. The relaxed pair

### 1.1 Definition

A walk can be given `Relax { sets: bool, edits: &[MarkEdit] }` (§3.1, §4.2). It is given by the verify job to the post-image
walk of `spec/verify.md` §5.2 step 1 and to the pre-image walk of step 4, both with the same value, and by the pair runner.
**No other walk has it**: not the map phase, `slip parse`, `records` or `query`.

While a unit is written, some writes are **sites**: a set site (§3.1) or a string site (§4.2). A site is admitted only when
its bytes go into the stream the unit's `finish(UNIT_TAG)` hashes (154 §6.6 step 10, seat conditions 1 and 2, and step 3c:
full walk, a unit's own stream, no key, no type digest, no profile frame, not numbering), or it is an entry of the unit's
own fact list (`spec/digest-kinds.md` §4.4 "Spellings", rule 6). A candidate site that fails any condition of its kind is
**not a site**: its bytes are the strict bytes.

For a determinate unit with at least one site:

```
relaxed(U) = H("slip.relaxed.v1", stream' ‖ list' ‖ sel)
sets(U)    = H("slip.relaxed.sets.v1", the payloads the set sites replaced, in order)
strs(U)    = H("slip.relaxed.strs.v1", per string site: the literal's type and bytes, in order)
```

`stream'` and `list'` are the bytes the unit's digest is the hash of, with each site's payload replaced as §3.1 and §4.2
say; `sel` is §3.2. The strict digest, the key, the names digest, every memo, counter and cause of the unit are what they
are without `Relax` (a pair and a mutation pin it: `relax` on changes no strict byte). A unit without a site, and an
indeterminate unit, has no relaxed digest.

```
RelaxedUnit := class, key, digest          the unit, by its strict digest
               relaxed, sets, strs: digest
               n_sets: uv, rowed: uv       §3.2
               marks: list<uv>             §4.2: indices of the claims its markers carry, ascending, no two equal
```

The walk returns one per unit that has one, for the groups it gives detail for (`Output.relaxed`). Nothing of it is in a
`digests` section.

### 1.2 The comparison: step 2r of `spec/verify.md` §4

After step 1a (WP-143, when built) and before a finding of step 2 or 3 is made. For a key `k` that is not indeterminate, in
`D` or in `V`:

> If `R(k)` and `A(k)` each hold exactly one digest, `dp` and `dq`, `k` is not exempt by `changed`, neither image has an
> alternate for `k`, both images have a `RelaxedUnit` for `(class, k, dp)` and `(class, k, dq)`, their `relaxed` are equal,
> and the conditions of §3.3 and §4.3 hold, the pair is an **accepted difference**: no `changed` and no `derived_changed`.
> Otherwise the finding is made as today.

- `sets` differ: the pair is a **pattern difference** (§3.3). `strs` differ: it has **changed strings** (§4.3). Both can
  hold. If neither differs the strict digests could not have differed: the job fails as for a `CompareError` (a defect of
  the walk).
- Step 4 (declared on one side, derived on the other), `removed`, `added`, `indeterminate` and the one-sided derived rules
  are untouched. A key with two units on a side is never relaxed.
- §4.1 is untouched: `G` is computed from the strict sums. A relaxed pair is always in `G`, because its strict digests
  differ. Equal sums verify as today, with nothing accepted.
- `Comparison` gains `accepted: Vec<Accepted>`; `verdict` ignores it, as it ignores `notes`.

### 1.3 What the verify job writes

A new section of a verify shard, `relaxed` (id assigned at cut time), present when the outcome is `ok`, the state is
`verified` or `mismatch` and at least one pair was accepted:

```
RelaxedUse := accepted: list<Accepted>      strictly ascending by (class, key)
Accepted   := class: GroupClass, key: KeyId, relaxed: digest
              pattern: bool                 `sets` differed
              n_sets: uv, rowed: uv         the post-image unit's; rowed <= n_sets
              strings: uv                   markers in the post-image unit's string sites; 0 iff `strs` equal
              file: bytes, name: str        as a finding's (spec/verify.md §6.1), for the report
```

A shard is this run's only if `pattern` or `strings > 0` in every entry, `pattern` is false when the declaration has no
namespace rule, and `strings` is 0 when the image is not an overlay with spans (§4.2). Counters: `verify.relaxed.accepted`,
`.patterns`, `.strings`, `.refused` (pairs with both records whose `relaxed` differ), `digest.relax.sites.sets`, `.strings`,
`.not_admitted`.

### 1.4 Cost

Per observer: nothing where the sums are equal. Where they differ the job already parses the pre-image (step 4); `Relax`
adds to each of the two walks one read of Kiln's rows (`specs_by_entry`, once), one lookup per candidate node, a second hash
over the units of the opened groups that have a site, and for G-str one origin lookup per string literal under a decay. The
comparison is per pair of units, never per pair of instantiations. **In a migration nearly every observer has an accepted
difference, so nearly every verify job parses twice.** That is today's rule for any observer that differs, but it doubles
the common case; it is O3, with the measurement that decides it.

### 1.5 Amendment of 154 §6.6: matched, and seats, under relaxation

A unit of an accepted pair is not *matched* (154 step 8: its digest differs), so a witness in an instance that holds an
`assert`, and a seat in a pattern that also holds `a == b`, would be lost, and with them most G-dep tokens of a real
template. So:

- **Step 8 gains**: a post-image unit is **relaxed-matched** when it is the post unit of an accepted pair. Step 9 reads
  "matched or relaxed-matched".
- **Step 10 gains**: with `Relax`, the walk notes, for a seat in a unit that has a relaxed digest, also `(c, k, relaxed,
  off')`, `off'` the offset in `stream'`. The pre-image walk of step 4 is given the watch list (the names of the
  declaration's tokens, as round 0 is) and returns its watched records with such seats for the opened groups. A post-image
  seat in a relaxed-matched unit joins the step-4 records with the same `(c, k, relaxed, off')`; their `specs` are the
  before-set, exactly as the map shard's are for a matched unit.
- **Why it holds.** Equal `relaxed` means equal `stream'`. A write of 154 step 3 (the declaration field of a resolved name)
  and a seat (the name of a dependent name node) are never inside a site's payload: a set site replaces a found set, a
  string site a literal. So the bytes at a witness and at `off'` are in the part both images have alike, and 154's argument
  ("equal bytes are equal trees with equal references") applies to `stream'` word for word. The step-4 walk is the trusted
  walk, and its strict digests are checked against the pre shard's before anything is compared.
- Cover (154 §6.7) is not amended; see O4.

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

Reader's checks, after 154's nine: 10. the checks of a `Token` on `file`, `lo`, `hi`, `name`; `qlo is not below lo`; 11.
`qualified` is strictly ascending by `(file, qlo)` and no `QToken` shares a byte of `[qlo, hi)` with another or with a
`Token`; 12. **`qualified without a namespace rule`**: `rules` holds no rule of kind namespace (§5.1);
13. `a version 5 container without a qualified token`. `qualified` is not part of `rules_id`. JSON: a member `qualified`
    after `tokens`.

A new piece, `qualified = 5: (text: bytes, ns: KeyId)`: `text` lexes as `[::] identifier (:: identifier)* :: identifier`. It
carries no spelled obligation (the name has no one referent). Its landings give the `QToken`s as 154 §5.2 derives `Token`s:
`[qlo, hi)` is the landed text, `name` its last identifier. `slip declare` line for the tree form: `qualified <ns> :: <name>
@ <path>:<line>:<column>`.

### 2.2 The walk's rule (post-image only)

For a walk given a `qualified` list that is not empty (154 §1.7 step 0 applies: no table with pattern nodes is
`unverifiable`):

1. **Declared entries.** An entry with no referent and the flag `DEPENDENT` whose name range is `(T.file, T.lo, T.hi)` **and
   whose qualified name begins at `T.qlo`** (`WrittenRefs::qualified_lo`, in the same file) is declared for `T`. Its pattern
   nodes are declared nodes (154 §1.7 step 2).
2. **Admission.** A declared node `e` is admitted when all hold: (a) it is an `UnresolvedLookupExpr`, not the template
   template parameter form; (b) its ADL bit is clear; (c) its qualifier (`expr_nns`) is present and every level is the
   global namespace, a namespace or a namespace alias: no type, no `decltype`, nothing dependent; (d) the reference to the
   namespace it denotes, written as `spec/digest.md` §3.4 "Named to find members" writes it for this node's found set, is
   `Ref::unit(k)` with `k == T.ns` (never `Ref::views`); (e) its name is the identifier `T.name`; (f) its found set is not
   empty; (g) the entry's set (Kiln §18.12) is present, closed, `how` `Qualified`, and its elements are, as entities, the
   node's set.
3. **Writing.** An admitted node is written, wherever a unit holds it itself (154 §1.7 step 3: full walk, a profile the unit
   was given as written, an own operand by 154 §2.3), **as the unqualified name it was**: ADL bit set, qualifier absent
   (nothing of it reaches the fact list either), then the name, the found set and the arguments as today. A declared node
   that is not admitted is written as today, and the entry counts it in `rejected` with the first failing letter.
4. Nothing else is read or written differently. An admitted node is never a set site of §3.1.

So the pattern's unit equals the pre-image's exactly when the pre-image had, at that node, an unqualified name subject to
argument-dependent lookup, of that identifier, with the same found set under the rules and the same arguments. That is
condition (ii), by the digest. Condition (i) is step 2 (c) and (d).

### 2.3 Per instantiation, and the run (amendment of 154 §6.2, §5.5)

- **Vouching is 154's, unchanged**: an entry declared for a `QToken` is outcome-only, not instantiated, vouched or covered
  by 154 §6.3, §6.6 (with §1.5 above) and §6.7, reading "the token's `was`" as `T.name`. The watch list of a run gains the
  `name` of every `QToken`. An entry with `rejected > 0` is **`rejected`**: never vouched, never covered, covers nothing.
- **The row obligation** replaces 154 §6.2's for a `QToken`: a row with an entity **passes** iff its `how` is `Qualified`
  and `Ast::spec_origin(row)` is an element of the entry's set. A failed row is recorded as 154's is, and the run is not
  verified.
- **Seen.** In an observer a `QToken` is *seen* if any entry of the table, with or without a referent, has its name range.
  Over the run, a `QToken` no observer sees is **`unseen`** and the run is not verified, as for a spelled obligation
  (`spec/verify.md` §10.3): a qualifier written where no parse reads it was written on the plan's word. One that is seen and
  never read (the name resolved at the definition everywhere) is `unused`: the holder's digest proves it.
- `token_use` gains `qualified: list<TokenSeen>`, as `tokens`, each `EntrySeen` with `rejected: uv` and `why: uv` (0, or the
  letter).
- The verdict over the run is 154's: `verified` only when every token of either kind is vouched or covered wherever it is
  read.

### 2.4 Soundness

What a wrong plan could try, and what happens:

| The plan | Result |
|---|---|
| qualifies with another namespace (`other::cast`) | 2 (d) fails if `other` has another key: pattern differs. If `other` only re-exports (`using llvm::cast;`) the set is equal and (d) fails all the same: the key is `other`'s |
| declares a `ns` that is not the qualifier's | 2 (d): `rejected`, pattern differs |
| qualifies with a type or a dependent scope | another node kind, or 2 (c) |
| the qualified lookup finds fewer, more or other declarations (a set that shrinks: one overload was visible through a directive of an outer scope) | the set is written in full; the pattern differs. §3 cannot accept it: an admitted node is not a set site |
| the pre-image name was already qualified, or parenthesised, or bound a member | the pre-image has no ADL bit or another node there: the pattern differs |
| an instantiation selected, by argument-dependent lookup, a function outside the set (checked with clang: `pre(other::Y{})` selects `other::cast`, `post` selects `llvm::cast`) | where a unit writes the call: that unit differs. Where none does (a signature's `decltype`): no witness, the entry is outcome-only, the token residue. If the call no longer compiles in a context that tolerates it: `row_vanished` |
| declares a token at a name that is not dependent | declares nothing (step 1); the reference's digest decides |
| declares a token nobody parses | `unseen` |

**The verifier does not rely on 09's R9.** `dependent_split` and `dependent_adl` are the plan's refusals; here a split set
is a set that differs, and a lost ADL callee is a unit that differs or residue.

What it does not show: an instantiation no observer makes (the qualifier closes the set for every future caller). That is
the limit of every verdict (`spec/verify.md` §8) and of 154.

Refused in version 1, each loud: a name whose pre-image form was not subject to ADL (`(f)<T>(v)`, `&f<T>`: the mapped node
has the ADL bit and differs); an operator-function-id or a `template` keyword after the qualifier; a name in a macro body or
made by a paste (no name range of tier 0 or 1).

## 3. G-pat: a definition-context set that differs

### 3.1 Set sites

With `Relax.sets`, a candidate is:

- (a) the found set of an `UnresolvedLookupExpr` (`.b`, the form that is not a template template parameter's) whose ADL bit
  is set and which has no qualifier, in the full walk; or its `Found` entry in the unit's fact list;
- (b) the `by_expr` list of an expression's `oper_lookups` set, when the set is present, in the full walk
  (`templ::expr_maps`); or its `Oper` entry in the fact list. A fold's set is one site.

It is a **set site** when also: it is not a node admitted by §2.2; the node is a pattern node of exactly one entry
(`PatternNode::Expr(e)`; for (b) `PatternNode::Oper(e, slot)`, one entry per slot, all taken); each such entry has the flag
`DEPENDENT`, no referent, and a found set (Kiln §18.12) with the flag `ADL` whose elements are, as entities, the set the
walk would write; and every row of those entries can be written (§3.2). Then:

- in `stream'` the payload (the count and the references; for (b) what follows the presence bit, which stays) is the one tag
  `RELAX_SET`;
- in `list'` a `Found` or `Oper` entry of a site has the payload `RELAX_SET`, and the list is written when an entry is due
  **or is a site** (the strict trigger depends on a set being empty; this one must not).

**Nothing else rides through.** Outside the payload every byte of the node is strict: its tag, the ADL bit, the name or the
operator, that no qualifier is there, the explicit arguments, the operands, the presence bit of an operator's set. A closed
set (`N::f(t)`, `(f)(t)`), a member lookup, a node Kiln did not join to an entry, a set inside a key, a type digest, a
candidate stream or a constant, and a G-dep node are strict. A name that the new chain turns into a non-function is another
node. `sets` holds what was replaced.

### 3.2 The selections: `sel`

`sel` is a count of the unit's set sites, then per site, in the order of `stream'` then `list'`: a count, then the rows of
its entries (Kiln §18.9, all of them, of every specialisation), each written into a scratch stream that touches nothing of
the unit, sorted by their bytes, duplicates removed:

```
row := ref(spec)                            as `write_ref` writes a reference from this unit, under the walk's rules
       uv kind                              1 an entity; 2 `SPEC_BUILTIN`; 3 none (`UNRESOLVED`, or no entity)
       ref(entity)                          kind 1 only; through `Ast::strip_shadow` and `Walk::entity` (154 §6.6 step 1)
       uv flags                             bit 0 `REWRITTEN`, bit 1 `REVERSED`
```

`how`, `found`, `adl` and `udir` are not written: a callee that ordinary lookup found before and only argument-dependent
lookup finds now is the same selection, and that change is the gap. If a `ref` cannot be written determinately (a cause, a
collision) the candidate is not a site. `rowed` is the number of sites with a row of kind 1 or 2; `n_sets` the number of
sites.

A post-image key under the rules is the pre-image's key, so equal `sel` says: at every set site of the unit, the two images
have rows for the same specialisations, selecting the same entity (or both a built-in, or both nothing).

### 3.3 The rule, the witness, the report

A pattern difference (§1.2) is accepted when **the declaration has a namespace rule** (the verify job sets `Relax.sets` only
then, and step 2r checks the declaration again). No declaration by the run names the unit. The conditions are §1.2's: one
unit a side, equal `relaxed`, which is: every byte outside the sites equal, and equal `sel`.

Over the run (`slip_verify::run`), for each `(key, relaxed)` that some observer accepted with `pattern`: it is **witnessed**
if some observer has it with `rowed >= 1`, else **unwitnessed**. `partial` counts those whose largest `rowed` is below
`n_sets` (a site in a branch every instantiation discards, or a shape Kiln gives no row).

```
"patterns": { "accepted": <n keys>, "pairs": <n>, "unwitnessed": [ { "key", "file", "name", "observers": <n> }, … ],
              "partial": <n> }
pattern differences accepted <n> in <n> observers, unwitnessed <n>, partial <n>
note: pattern unwitnessed <file> <name>          at most 100, then `…: <n> more`
```

A note by default. Under `--strict-patterns` a run with an unwitnessed pattern is **not verified** (one more condition of
`spec/verify.md` §9.3), each listed as `pattern_unwitnessed`.

### 3.4 Soundness

- **What is given up.** A unit's digest held its definition-context set. That set decides nothing by itself: it is an input
  of overload resolution in each instantiation, with the functions argument-dependent lookup adds there. G-pat replaces "the
  input is equal" by "the result is equal wherever an observer has one".
- **Every unit that writes a selection is compared as today.** An instantiation's body writes its callee; nothing of §1
  touches a unit whose own bytes are strict-equal or strict-different outside a site. `s12` (b) with a body: the post-image
  does not compile (`not_parsed`, no verdict).
- **A selection only an outcome shows** (a `decltype` in a signature, a `noexcept`, a requirement) is what `sel` is for: the
  rows differ, `relaxed` differs, the pair is `changed` as today.
- **Viability that depended on the hidden declaration.** (i) It was selected: the row names another entity now, or a
  built-in, or the instantiation fails. (ii) It was a candidate that lost: removing it cannot change the winner. (iii) A new
  candidate of the new chain wins, or ties: the row changes, or the call fails. (iv) The failure is tolerated (SFINAE, a
  requirement; checked with clang: `has(P{})` is 1 before and 0 after): Kiln records no row for a failed substitution
  (§18.13.6), so a row **vanishes or appears**, and `sel` is two-sided: both differ. A specialisation that stops existing is
  also a `removed` or one-sided unit by the rules of today.
- **A selection in an instantiation no observer has** is not shown. With no row at all the pattern is `unwitnessed`.
- **Rows keyed by a template** (a concept, an alias template: one key, one row per distinct resolution): `sel` compares the
  set of resolutions, not which arguments gave which. The satisfaction or the type each use got is in the unit that asked,
  compared as today.
- **Assumed of Kiln**, as 154's A0 to A2 assume for a referent: a row's entity is what the instantiation selected; rows are
  a function of the program, not of instantiation order (§18.9.1); a row exists exactly when the instantiation reached the
  token (§18.13.6).
- **The named hole.** A selection for which Kiln records no row *and* that no unit writes: at the pin, a name in a
  requires-clause written on a lambda, and a name in a generic lambda's body that depends only on a parameter of the
  enclosing template (154 §0.3), when it sits in an unevaluated operand. Its outcome is compared; which function gave the
  outcome is not. It shows as `partial`. Request KG3.

## 4. G-str: an edited argument that is also stringised

### 4.1 What happens

`assert(isa<X>(v))` and `EXPECT_EQ(a, b)` substitute the argument and also pass `#arg`. The literal's bytes and its type
`const char[N]` are in the holder's stream; a requalified name changes both. `[cpp.stringize]` (checked with clang): the
string is the spellings of the argument's tokens **as collected for that expansion**, one space where there was white space,
`"` and `\` escaped inside string and character literals; an argument forwarded through another macro arrives pre-expanded.

### 4.2 Spans, claims and string sites

**Spans.** `Overlay` version 2 gives each file the applied edits:

```
OverlayFile := path, pre, post                as today
               spans: list<Span>              strictly ascending and disjoint in both coordinates
Span := pre_lo, pre_hi, post_lo, post_hi: uv  pre_lo <= pre_hi, post_lo <= post_hi
```

Apply writes them; the trusted base **checks them against the bytes** when it loads the overlay (a new guard, after O3): the
bytes of the pre and the post content outside the spans are equal, gap by gap, and the sizes agree. Else `unverifiable`,
reason `overlay: spans do not match the contents`. A version 1 overlay and the tree form have no span, and G-str does
nothing (O5).

**A markable edit** is a span whose post range is exactly the range of one claim: one spelled obligation `[lo, hi)` (no
second obligation at that range), or one `Token` `[lo, hi)`, or one `QToken` `[qlo, hi)`. `Relax.edits` is the list of them,
given only when the declaration has a namespace rule: `MarkEdit { file, pre: (lo, hi), post: (lo, hi), claim: uv, payload
}`, with `payload` = `uv 1, key` | `uv 2, was, now`
| `uv 3, ns, name`. A walk reads the `pre` range in the pre-image and
the `post` range in the post-image. An edit of several pieces, or with a literal piece, is not markable.

**A string site** is a `StringLiteral` written in the full walk into the unit's own stream, with all of:

1. It is the operand, through parentheses only, of an array-to-pointer decay written in the same stream: the value is passed
   on. A literal whose array is read (`sizeof`, a deduced bound, an initialised array, a constant evaluation, a template
   argument) is strict, as `spec/digest.md` §9 rules for a name-derived string.
2. Its kind is ordinary; its location is valid; Kiln's preprocessing record is on; `origin(loc)` is `Made { exp: Some(e),
   kind: Stringize }`; `made(loc)` has `arg` and is not `va_opt`; `e` is not `REGROUPED`.
3. **One token.** The literal's bytes are the decoded text of that made token (`made_text`). (Kiln gives a literal one
   location; a concatenation `"x" #e` fails here: KG1.)
4. **Alignment.** With `t_1 … t_n` the tokens of `args(e)[arg]` (`n >= 1`) and `sp_j` the bytes at each one's spelling
   location, the literal's bytes are exactly `sp_1 s_2 sp_2 … s_n sp_n`, each `s_j` empty or one space (read left to right:
   no token begins with a space, so the reading is unique).
5. **Edited tokens.** `t_j` is edited by markable edit `m` when its spelling location is in a file with `m`'s subject path,
   not re-encoded on load, and its bytes lie inside `m`'s range of this image. A maximal run of consecutive tokens edited by
   one `m` is a **marked run** only if its first token begins at the range's `lo` and its last ends at its `hi`; a run that
   does not makes the literal strict. At least one marked run.

In `stream'` the literal's row is: its tag, `RELAX_STR`, its kind, its element type (no bound), then the **marked content**:
a count, then in order `uv 0, bytes` for each maximal stretch of tokens outside marked runs (their spellings with the `s_j`
between them) and `uv 1, payload` for each marked run. The `s_j` on either side of a marked run is not written. `marks`
collects the `claim` of each marker; `strs` the literal's strict type and bytes.

### 4.3 The rule and the report

A pair with changed strings (§1.2) is accepted when also: the two units' `marks` are equal, and **every claim in them holds
in this observer**: a spelled obligation is in this parse's `held` (`spec/verify.md` §10.2); a `Token` or `QToken` is read
here, and a `QToken`'s entries have `rejected` 0. Otherwise the pair is `changed`.

Each accepted pair with `strings > 0` is a **note** `strings_changed` (key, file, name, count), in the shard (§1.3) and the
report:

```
"strings": { "changed": <n keys>, "markers": <n> }
note: stringised argument changed <file> <name> (<n>)     at most 100, then `…: <n> more`
```

Under `--strict-strings` each such pair is a finding of kind `strings_changed`, ranked with `names_changed`
(`spec/verify.md` §6). Notes are not findings otherwise, as §4.4 there has it.

### 4.4 Soundness

| Case | Result |
|---|---|
| a string change outside an applied edit range | the token is not in a marked run; its bytes are in the marked content; `relaxed` differs |
| the edit range holds more than the claim (a plan that declares a wide span) | not markable unless the post range **is** one claim's range; and the bytes outside spans are checked equal by the guard |
| white space | between two unmarked tokens it is written. Beside a marker it is not: it is file bytes outside every span (equal by the guard) or bytes of the replacement (inside the edit) |
| an argument stringised and never substituted (`#define NAME(x) #x`) | no reference answers the claim in this observer: it does not hold here, the pair is `changed`. A string that is the only use of the bytes is never masked |
| stringised in one holder, substituted in another | the claim holds; the string's holder gets the note; the other holder is compared as today |
| nested stringising: `#x` passed to a macro that stringises again | the outer literal's argument token is a made token (spelled in scratch space): never edited, written by its bytes; they differ; `changed`. The inner literal, if the program keeps it, is its own site |
| double expansion (`__STRING`, `_LIBCPP_TOSTRING(x)` → `TOSTRING2(x)` → `#x`) | the tokens of the inner argument are the pre-expanded tokens; each has a spelling location in the file or in a macro body, so 5 applies. A macro name expanded on the way arrives as its body's tokens: edited only if the body's bytes are in a markable edit (tier 2) |
| the marker | carries the claim, not a position: two edits cannot stand for one another, and the string cannot be accepted as naming `K` where the same bytes, substituted, denote something else (the obligation fails: the run is not verified, and the claim does not hold here) |
| the substituted expression changed its meaning | not G-str's: the expression is in the holder's stream, strict |
| the length is observed (`sizeof(#x)`, a deduced bound, a `constexpr` that reads it) | condition 1 fails or the value is written by value elsewhere: `changed` |
| a string that a pointer constant names (`static const char *const k = STR(x);`) | the variable's value writes the string by content: strict, `changed` |
| an inserted or removed token (an empty range in one image) | one image has no marked run: `relaxed` differs. Version 1 accepts replacements only |

What it shows: outside the spelled names the run respelled, the string is what it was; inside, it is a spelling that the
same bytes, as code, resolve to the declared entity in this observer. What it does not: that a program which **reads** the
string (a test that matches a failure message, a registry keyed by `#x`) behaves as before. That is the note, and
`--strict-strings`.

## 5. Interactions

### 5.1 A run without a namespace rule is not weakened

| Gap | Enforced by |
|---|---|
| G-dep | the reader of `Declared` refuses `qualified` without a rule of kind namespace (check 12): no walk is ever given such a list |
| G-pat | the verify job sets `Relax.sets` iff the declaration has such a rule; `compare` is given the same bit and refuses a `pattern` pair without it; the fold refuses a shard that has one |
| G-str | `Relax.edits` is empty without such a rule; `compare` refuses `strs` that differ without it |

With `Relax` off and no `QToken`, no byte, record or section differs from today (an `inert.rs` test per gap, as 154 §7). O6
asks whether the gate on G-str and G-dep should later be lifted for a rename.

### 5.2 The packages around it

- **154 stage 1** (the walk): §2.2 is one more branch at the name writer, after the join; §3.1 and §3.2 read the same join
  and the same rows. **Stage 2** (formats): `DECL` 5, the piece `qualified`, `token_use.qualified`. **Stage 3** (verify):
  §1.5, §2.3. **Stage 4** (the rename) is not touched; 09's R9 is the planner here.
- **WP-156** (operand units): an operand unit is a unit like any other. It gives a witness to uses 154 calls outcome-only,
  so fewer tokens are residue. A literal in an operand is not passed on (§4.2 condition 1). No change to either design.
- **WP-143** (alternates): a key with an alternate is never relaxed (§1.2). The units that have alternates are
  using-directives and namespace aliases, which hold no expression and so no site.
- **WP-112** (names): independent. An `assert` holder has a names note (its `__PRETTY_FUNCTION__`) and a strings note.
  `names_changed` is computed for keys with an entry on both sides whatever their digests, as today.
- **08 §9** (the holed digest): the same shape, a second hash of a unit with marked places, with a different purpose (sites
  of structural edits). The two must be **one implementation of "a unit's bytes with places replaced"**: a hole and a site
  are both a splice of the hashed stream, and a unit may have both. Whoever builds second reuses `stream'`; the domains stay
  apart (`slip.relaxed.v1`).
- **`scheme`** (`spec/digest.md` §11) stays 3: no stream, key or table of a `digests` section changes; a relaxed digest is
  never stored in one. `DECL` 5, `OVLY` 2 and the shard sections `relaxed` and the wider `token_use` are format versions of
  their own.

## 6. Cases

Pairs are `crates/slip_digest/tests/rules/gaps/<gap>/<name>/` with a pre and a post tree, the declaration, and the expected
lines; run by the pair runner with the verify job's functions (154 stage 1's runner). "equal" = no finding; "finding" = the
named kind.

### 6.1 G-dep

| Pair | Expect |
|---|---|
| `cast-qualified` (`cast<T>(v)` → `llvm::cast<T>(v)`, one instantiation with a body) | equal, vouched |
| `global-colons` (`::llvm::cast<T>(v)`) | equal |
| `through-alias` (`L::cast<T>(v)`, `namespace L = llvm`) | equal |
| `two-views` (stayer code names a mover: `acme::make<T>(v)`, `ns` the old namespace) | equal |
| `in-decltype-signature` (the name in a trailing return type; key equal by 154 §2.3) | equal pattern; outcome-only, residue |
| `not-instantiated-covered` (two observers, one instantiates) | equal, covered |
| `in-assert` (the token inside `assert` in a template) | equal with §4, note |
| `beside-operator` (same pattern has `a == b` whose set differs) | equal by §1.5, pattern accepted, vouched |
| `other-namespace` (`other::cast`, `other` declares its own) | finding `changed`, `rejected` (d) |
| `reexport-namespace` (`other` has `using llvm::cast;`) | finding, `rejected` (d) |
| `wrong-ns-key` | finding, `rejected` (d) |
| `set-shrinks` (an overload visible through an outer directive) | finding `changed` |
| `adl-lost-body` (clang-checked shape) | finding `derived_changed` |
| `adl-lost-signature` | outcome-only, never `verified` |
| `already-qualified`, `parenthesised` | finding `changed` |
| `resolved-at-definition` (one non-template `f`) | equal, token `unused` |
| `nobody-parses` (the token in a skipped group) | not verified, `unseen` |
| `no-namespace-rule` | the declaration is refused |

Mutations to kill: 2 (b) dropped; 2 (c) accepting a type level; 2 (d) accepting `Ref::views`, or comparing with the own key
instead of `T.ns`; 2 (f) or (g) dropped; step 1 without the `qlo` test; step 3 writing the qualifier, or not setting the
bit; an admitted node taken as a set site; the row obligation accepting `Adl`; `unseen` folded as `unused`; check 12
removed; `rejected` entries vouched.

### 6.2 G-pat

| Pair | Expect |
|---|---|
| `s12-a` (operand's operator found by ADL either way) | accepted, witnessed |
| `s12-b-body` | post-image does not parse |
| `s12-b-requires` (`has<T>`: the row vanishes) | finding `changed` (`sel`) |
| `call-set-grows` (`swap(a, b)`, the destination declares `swap`) | accepted |
| `stayer-loses-mover` (a dependency's template, an owned operator before it) | accepted (the correction of §0) |
| `selection-changes-signature` (`decltype(a == b)`, a new better candidate, same type) | finding `changed` |
| `selection-changes-body` | finding `derived_changed`, and the pattern `changed` |
| `builtin-to-user` (a `SPEC_BUILTIN` row becomes an entity) | finding |
| `rewritten-flag` (`!=` direct before, `==` rewritten after) | finding |
| `fold-operator`, `generic-lambda-in-function` | accepted |
| `fact-list-empty-to-nonempty` (a signature operand whose set was empty) | accepted (`list'` trigger) |
| `never-instantiated` | accepted, `unwitnessed`; not verified under `--strict-patterns` |
| `discarded-branch` | accepted, `partial` |
| `closed-set-differs` (`N::f(t)`), `name-becomes-variable` | finding `changed` |
| `other-byte-differs` (set differs and one literal) | finding `changed` |
| `two-units-one-key` | finding |
| `no-namespace-rule` (a rename run, a set that differs) | finding `changed` |
| `lambda-requires-no-row` (the named hole) | accepted, `partial`; pinned so a Kiln row turns it |

Mutations: a closed or qualified set taken as a site; the entry's-set check dropped; `sel` without `kind`, without `flags`,
without `spec`, or with rows of the first specialisation only; `how` written (kills `s12-a`); `list'` trigger left strict;
the namespace-rule bit ignored in `compare`; multiplicity two accepted; `relax` on moving a strict digest; `witnessed`
computed per observer instead of over the run.

### 6.3 G-str

| Pair | Expect |
|---|---|
| `assert-requalified` | accepted, note 1 |
| `expect-eq-both` (two arguments, two literals) | accepted, note, markers 2 |
| `double-expansion` (`TOSTRING(x)` → `TOSTRING2(x)` → `#x`) | accepted |
| `dependent-token-in-assert` (154's and a `QToken`) | accepted |
| `outside-range` (a second, unclaimed edit in the argument) | finding `changed` |
| `never-substituted` | finding `changed` |
| `wide-span` (the span covers the whole argument) | finding |
| `spans-lie` (a span that hides a changed byte) | `unverifiable`, the guard |
| `nested-stringise` | finding |
| `concatenated` (`"x: " #e`) | finding (KG1) |
| `sizeof-literal`, `constexpr-pointer` | finding |
| `obligation-fails` (the bytes denote another entity) | not verified, and `changed` |
| `strict-strings` | finding `strings_changed` |
| `tree-form`, `no-namespace-rule` | finding `changed` |
| `whitespace-outside` (a space added between two unmarked tokens) | finding |

Mutations: condition 1 dropped (bound hidden); condition 3 or 4 dropped; a partly covered token marked; the run-boundary
test of 5 dropped; the marker without its payload; `marks` not compared; "holds here" read from another observer or from the
run; a non-markable span marked; the span guard skipped; the unmarked stretches not written.

## 7. The cut

One digest branch merges at a time, so the order is fixed.

| Package | Does | Size | Needs | STOP |
|---|---|---|---|---|
| **M4-V2a**, relaxed pairs and G-pat (TB) | §1.1 to §1.4, §3, §5.1; `spec/verify.md` §4 step 2r, §7.1; `spec/digest.md` §8 | M | 154 stage 1 (the join and the rows reader); this note reviewed | stage 0 probe: a candidate of §3.1 that is not a pattern node of an entry in more than 1% of candidates on the corpus (KG2); a strict digest that moves with `Relax`; any accepted pair on a corpus run without a namespace rule |
| **M4-V2b**, G-dep (TB) | §2, §1.5 | M | 154 stages 1 to 3; V2a | stage 0 probe: Kiln's form of `N::f<T>(v)` is not §2.2's (KG4); `vouched` rises against 154's census for a reason other than §1.5 |
| **M4-V3**, G-str (TB) | §4; `OVLY` 2 in `slip_model` and `slip_apply` (the writer is not TB; the reader and the guard are) | M | V2a | the alignment of §4.2 fails on more than a handful of `assert` literals of the corpus (KG5); a literal that is one token by condition 3 and is not |

09's cut is corrected so: V2 is two packages, and V3 needs V2a, not only this design. V2a and V3 do not need 154's tokens;
rung 1's unit-test observer needs V3, so the path to it is 154 stage 1, V2a, V3. Each has an independent review; the
reviewer gets this note's §1 to §6 and the specifications, not §0.

## 8. For Kiln (drafts, in the style of 05 §3)

| Id | Request | Today (the pin, read) | Interim | Size |
|---|---|---|---|---|
| KG1 | **String pieces.** For a `StringLiteral`, the location of each string-literal token it was joined from, in order. | one `loc()`, the first token's | §4.2 condition 3: a literal that is not one made token is strict | S |
| KG2 | **The set join, stated and tested.** Every `UnresolvedLookupExpr` with ADL and every expression with an `oper_lookups` set, parsed with recording on, is a pattern node of an entry whose §18.12 set is the node's set; a CI test over the §18.8 directories. | §18.9.4 lists recording sites; the statement is not made | §3.1 checks it per candidate; a miss is strict (a finding) and counted | S |
| KG3 | **Rows for the rowless shapes**: a requires-clause written on a lambda; a name in a generic lambda's body that depends only on the enclosing template's parameter. (154 "For Kiln" asks the same.) | no row | the named hole of §3.4, visible as `partial` | S–M |
| KG4 | **Confirm** `N::f<T>(v)` with dependent arguments: an `UnresolvedLookupExpr`, ADL clear, `expr_nns`, a `DEPENDENT` entry with a closed set `how=Qualified`, also when one function template is found; rows `how=Qualified`. | §18.12.2 says so for "several overloads" | stage 0 of V2b; a name resolved at the definition needs no token | S |
| KG5 | **Stringised parts.** For a `Made { Stringize }` token: the argument tokens with "white space before" as the preprocessor used it. | `args(e)` tokens, no flag | §4.2 condition 4 reconstructs it and fails closed | S |

None blocks: each interim costs findings or `partial`, never a verdict.

## 9. Where the text lands

§1 to §5 are written as the normative text. The implementing package moves each part, unchanged in meaning, to:

| Part | To |
|---|---|
| §1.1, §3.1, §3.2, §4.2 (sites, `stream'`, `sel`, marked content) | `spec/digest.md` §8 (sets), §9 (a stringised literal, beside name-derived strings); `spec/digest-kinds.md` §4.4 rule 6 (the `list'` trigger) and the rows `UnresolvedLookupExpr.b`, `oper_lookups`, `StringLiteral.a` |
| §1.2, §3.3, §4.3 | `spec/verify.md` §4 (step 2r), §4.4 (notes), §6 (kinds `strings_changed`, `pattern_unwitnessed`), §7.1 (`--strict-patterns`, `--strict-strings`, the report), §9.3 |
| §1.3, `token_use.qualified` | `spec/model.md` §8 |
| §2.1 | `spec/verify.md` §2, §2.3; `spec/edits.md` §4.2 (the piece), §6.2 |
| §2.2, §2.3, §1.5 | `spec/landed/edits/WP-154.md` §1.7, §6.2, §6.6 as amendments, then with it to `spec/digest.md` |
| §4.2 spans and the guard | `spec/edits.md` §7.1; `spec/verify.md` §5.3 |
| §3.4 and §4.4 "does not show" | `spec/verify.md` §8 |

## 10. Open, for the coordinator

- **O1. G-pat for stayers.** §0's correction. Keep (recommended: the condition is the same and LLVM's late-included
  dependency headers need it), or narrow to units whose key a namespace rule maps and let 09 pin the rest.
- **O2. The strict flag.** `--strict-patterns` as defined, or unwitnessed patterns as residue of category `dependent`
  (`verified_with_residue`). The first is the package's words.
- **O3. Two parses per verify job.** Measure at rung 1: the share of observers with an accepted pair, and verify's
  worker-seconds against 09 §13.4's 20. If it breaks the budget, the answer is a relaxed sum per group in the map shard for
  sets only (a design of its own, with a `scheme` move); G-str cannot have one.
- **O4. Cover across observers whose patterns differ at set sites.** 154 §6.7 compares homes by strict digest; two observers
  that include one header after different owned headers then do not cover each other, and G-dep tokens in shared headers
  become residue. Recommended: a home's digest is the relaxed digest when the unit has one. Not specified here: §6.7's
  argument must be re-read by V2b's reviewer first.
- **O5. G-str in the tree form** (`slip verify` on two trees): no spans. A declared span list checked against the two trees
  by the same guard would do; not designed.
- **O6. The gate.** G-dep and G-str are sound without a namespace rule (a rename inside `assert`; 08's `requalify`). The
  package's STOP forbids it today; lifting it is checks 12 and §5.1's third row.
- **O7. Insertions inside a stringised argument** (08's `wrap`): refused in version 1 (§4.4, last row). A marker at a
  position between tokens is possible; it needs the edit's position among tokens of macro origin, which Kiln does not order.
- **O8. `partial` under a strict flag.** `--strict-patterns` judges `unwitnessed` only, as the package rules. Whether
  `partial` should fail too depends on how many discarded branches LLVM has; measure.
