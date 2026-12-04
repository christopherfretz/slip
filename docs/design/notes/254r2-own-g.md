# Design 254r2: bindings from Kiln's rows, one opening class, a key inside every shard

Second Fable revisit of WP-254 (OWN-G), triggers (a) and (b). Written 2026-12-03 11:38 EST.
Unit head read and probed: `origin/wp/254-own-g` `3031b0aac`. Kiln read at Slip's pin
`647e2d61f` and at `origin/main` `a810a7632`. This note supersedes design 254r
(`docs/design/notes/254r-own-g-spelling-and-kept.md`) where the two differ; everything
of 254r not named here stands.

Evidence, all under `254r2-own-g/` (logs kept outside the repository):

- `cxx/gen_cases.py`, `cxx/results.txt`: 17 cases, 49 images, clang++-19 `-std=c++20`,
  0 unexpected.
- `probes/kiln_rows_probe.rs.txt` and `.out`: the declarative written-ref rows Kiln records
  at the pin for 40 shapes (run in a worktree at `3031b0aac`).
- `probes/slip_shapes_probe.rs.txt` and `.out`: what the unit at `3031b0aac` answers for six
  shapes (fold to convergence).

Statements about Slip that I ran are marked **(run)**. Statements from reading the code
are marked **(read)** and the fix round confirms them.

Lists in every example: owned `.`, rebuilt `gen`, read-only `dep`;
`relocate legacy => ::acme`.

## 0. The answer in twelve lines

1. **Store (WA-1, class D).** The key moves into the shard, written by the worker that
   made it. `survey.<plan>.meta` is deleted from the design: never read, never written.
   The fold opens a shard only by **content id**, and an id is accepted only from this
   run's own pool summary, or after the reuse rule accepted those exact bytes.
2. 254r's F4 asked *what the key covers* and never *what the key is attached to, and who
   writes it*. One coordinator-written line cannot describe N worker-written files.
3. **B-qual (MF-1, SF-3, FU).** The walk is over Kiln's written-ref table: every row of
   role `Redecl`, `SpecTarget` or `Elaborated`. No declaration is visited, so no
   declaration filter exists. The held entity is the row's own `entity`, plus the classes
   its qualifier names. `Bindings::of_decl`, `qualifier_tokens` and the holder list go.
4. Kiln already records every shape: 40 probed, one declarative row each **(run)**.
   Explicit instantiations have rows too; their `enclosing` is the translation unit, which
   is why the declaration walk never saw them. `explicit_inst_qualifiers` is not needed.
5. A declarative row binds through its qualifier **and** through the opening it lies in.
   Both are binding tokens; one rebuilt token holds. (New variant found: a rebuilt
   fragment spelling `legacy::` inside an owned opening moves today and clang rejects it.)
6. **Opening class (MF-2, class E).** 254r narrowed bit 5 to "the name token is
   rebuilt-spelled" while the plan's H check kept "the opening lies in a rebuilt file".
   Two predicates for one fact. The fix is one function, `opening_class`, total over
   (name spelling) × (file the opening lies in), read by the fact, the H check and the
   block planner.
7. An opening that lies in a rebuilt file is a rebuilt root whatever spells its name:
   **S1g, no refusal**. The reviewer's test name `…_refuses_macro_body` is changed to
   `…_stays_s1g`; §2.3 says why.
8. **SF-4.** One *derivation* of the units a member writes (`member_units`), called by
   all six sites; the five inline copies are deleted. Two *traversals* stay, because they
   answer different questions (where the text is, against whether it is there at all).
9. **Q2.** A keyword-only opening is an owned binding and moves. Corrected text in §5.
10. Kiln requests: none blocking. One small record, `WrittenRefs::declared`, and the
    completeness contract for declarative rows (§7).
11. `PpRecord::spelled_in` (254r's KR-254r-1) is on Kiln main (WP-4183), not at Slip's
    pin. `spelled_class` adopts it when the pin holds it; not a condition of this round.
12. Closed this round: D, A/E for B-qual, E for openings, B for the per-member
    derivation. Invariants in §8.

## 1. The store: a key inside every shard (WA-1)

### 1.1 Why F4 missed it

254r §4 chose the right *content* for the key (the digest of the running binary) and put
it in the wrong *place*. Three properties of `survey.<plan>.meta` make any key in it
unsound, whatever it holds:

- **Granularity.** One record per plan describes a set of shards. Any run that writes a
  subset breaks the description: `--only`, `--limit`, an interrupt, a failed observer.
- **Writer.** The coordinator writes it, after the map, about files the workers wrote. It
  is a claim, not a record of production.
- **Lifetime.** It is never removed before a map, so an old claim survives an interrupted
  map that has already replaced some of the shards.

254r's audit line ("no other store reuses FactBlobs") audited the **readers**. The hole
is on the **writer** side: who can change a shard without changing the key. The same
hole exists for `files_id`, which also lives only in the meta: a partial map under other
ownership lists rewrites the meta and the unmapped shards pass.

### 1.2 The key model

**A shard carries its own key, written by its producer, in the same atomic publish.**

A round-0 survey map shard already holds most of it **(read)**:

| key part | where the producer records it |
|---|---|
| plan, observer, phase, round | the store address and the shard header (`publish_shard` checks them) |
| the rule (`--from`, `--to`) | section 40 `facts.rule` |
| the ownership lists | section 43 `owned_lists.files` (the id of the run's `Ownership` blob) |
| every input file, by content | `inputs`, and section 28 `negatives` |
| **the tool** | **missing; new section, below** |

New shard section `made_by` (the next free ignorable section number of `spec/model.md`
§8): `MadeBy { tool: Digest }`.

- Written by the **worker**, from the worker's own image, present exactly when section 40
  (`facts`) is present.
- `tool` is the content digest of the image the process runs: read once at process
  start, from `/proc/self/exe` where that exists (it is the running inode, even after the
  path was replaced), else from `std::env::current_exe()`.
- The coordinator never passes a digest to a worker. A key the consumer hands to the
  producer is the meta again.
- A worker that cannot read its image writes no `made_by`; such a shard is never valid.

`survey.<plan>.meta` is not read and not written. A survey removes the file by its exact
path if a store has one. `FACT_EXTRACTOR_EPOCH` and `SurveyMeta` are deleted; the `slip=`
and `kiln=` strings stay in the run record, where they already are.

### 1.3 The reuse rule R

One function, `survey_key::valid(store, key, observer, memo) -> Result<(Shard, Digest), Stale>`,
with `key = (plan_id, rule, files_id, tool)` of the running coordinator. It returns the
decoded shard and the content id of the bytes it accepted. A shard is valid iff all hold:

1. it decodes and names this observer, phase `map`, round 0;
2. `outcome.status == Ok` and `outcome.errors == 0`;
3. `made_by` is present and `made_by.tool == key.tool`;
4. `facts` is present and `facts.rule == key.rule`;
5. `owned_lists` is present and `owned_lists.files == key.files_id`;
6. `digests` is present, and every blob of `facts.blobs` is in the store;
7. every `inputs` entry has its recorded size and content on disk, and every `negatives`
   path is still absent (the memo across observers stays, as today).

`Stale` names the first failed condition; the survey prints one line per stale observer
at `-v`, and a count otherwise.

### 1.4 The read gate

The fold and the census take their shards from `KeyedShards`, which replaces
`StoreShards` in `migrate_survey.rs`. It holds `expected: Vec<Option<Digest>>`, one
content id per selected observer, and `open(i)` returns the bytes only when their content
id equals `expected[i]`; otherwise the observer has no shard (it is unparsed, and the
census says so).

An id enters `expected` by exactly two routes:

- **Reuse** (no map this run): every selected observer's shard passed R; the id is the
  one R returned. The bytes the fold reads are the bytes R accepted.
- **Map** (any selected observer stale): the pool maps the selected observers, as today
  (all or nothing). The id is the observer's last `shard` in this run's record
  (`verify_cmd::last_shards`, the pattern `this_runs_shard` already uses). Each is then
  checked with R's conditions 1 and 3 to 5. A `made_by.tool` that differs from the
  coordinator's is an error for the whole run (`workers ran another slip binary`), not a
  stale observer: the binary was replaced under a running survey.

So an interrupted, failed or partial map cannot leave a shard the fold will read: a
shard not written by this run is read only if R accepted it under this run's key.

### 1.5 Every other read of a shard (the reviewer's Q6)

"Reuse" means: skipping a computation because a stored result is taken to equal what this
binary would compute now. A **pipeline input** is different: a later command is specified
to consume what an earlier command wrote.

| site | what it reads | kind | key today **(read)** | verdict |
|---|---|---|---|---|
| `migrate_survey.rs` `can_reuse_round0` | round-0 facts | reuse | the meta | **fixed: R** |
| `migrate_survey.rs` census and fold after a map | round-0 facts | reuse of whatever is at the address | none | **fixed: the gate** |
| `verify_cmd.rs:314` `this_runs_shard` | verify shard | this run's output | content id from the run record | sound; it is the model for the gate |
| `transform/map.rs:111` | this run's map shards | this run's output | read for observers the summary reports `Ok` | sound |
| `transform/store.rs:59`, `reduce.rs:80` | a round's map shards | pipeline input | the round's latest map run record selects observers; `edits.transform` names the request | not a cache; by address, see residual 1 |
| `transform/apply.rs:443` | verify shard | pipeline input | the result's round | not a cache |
| `verify_cmd.rs:347`, `verify_job.rs:1646` | the pre (map) shard | pipeline input | observer, phase, round; the verdict names the pre shard's id; `digests.scheme` | not a cache; see residual 2 |
| `enumerate.rs:180`, `declare.rs:2281` | owned lists, existing openings | pipeline input | `owned_lists.files == files_id`; the latest map run record's `tool_kiln` string | not a cache; see residual 2 |
| `pool.rs:913` `check_shard` | the shard a worker just reported | this run's output | content id from `Done` | sound |
| FactBlobs, `OwnedList` blobs, plans | blobs | content-addressed | their own digest | sound |
| `census.json`, `basis.0` | outputs of the survey | rewritten by every run | none needed | see residual 3 |

Residuals, named so the next review does not rediscover them. None is in round 3:

1. Stage commands read a round's map shards by address, selected by the latest run
   record, not by the ids that record holds. A unit of its own: read by the record's ids.
2. Pipeline inputs cross binaries on hand-kept versions (`digests.scheme`, `tool_kiln`).
   A mismatch there is a false `mismatch`, which fails closed. The general cure is
   `made_by` on every shard and a refusal when a pre shard's tool differs. It changes
   every shard's content id, so it is a unit of its own (store provenance), not this
   round.
3. A partial survey rewrites `basis.0` and `census.json` for its selection. Nothing in
   this unit reads them back; a later command that does must name the selection it needs.

### 1.6 What is not built

- No per-observer re-map. With R it would be sound (map only the stale observers), and
  it is the next unit if LLVM surveys are interrupted often; round 3 keeps all or nothing.
- No override flag, no source hash, no epoch constant.
- No `made_by` on shards without `facts`.

## 2. Bindings (MF-1, SF-3, MF-2, FU)

P1 (whose entity: verify §2.1) is unchanged. P2 (can the text that binds it to `legacy`
be rewritten) keeps 254r's spelling rule for one token (`spelled_class`) and its
precedence S1 > S1g > refusal > moves. What changes is **which tokens are asked about,
and how they are found**.

### 2.1 Three sources, each total over a Kiln table

Text binds an entity to `--from` in exactly two ways: it declares the entity inside an
opening, or it names the entity with a declarative name. Slip reads three Kiln tables,
each from end to end:

| source | Kiln record | what it yields |
|---|---|---|
| **openings** | every `Namespace` declaration that is a root `--from` opening; `Ast::namespace_def(d).name` per chain component; `decl_extents` for where the opening lies | `opening_class(root)` (§2.3) |
| **declarations in an opening** | `ast.decls`, lexical context | the entity of each declaration lexically inside a rebuilt root (today's loop; unchanged) |
| **declarative rows** | `ast.written_refs.iter()`: every row whose role is `Redecl`, `SpecTarget` or `Elaborated`; `qualifier` links to the `Nns` rows; `enclosing` | `bound_rows()` (§2.2) |

`Bindings` becomes: `opening_class(root)` memoised; `bound_rows()` computed once per
unit; and one set `rebuilt_bound: HashSet<DeclId>` built once from the three sources and
read by all three consumers (the `made`/`fixed` rows, the extra candidates, the friend-tie
rows at `ownership.rs:785`). `of_decl`, `qualifier_tokens`, the `rows` map keyed by
holder, and the holder list (`d`, pattern, described template, lexical friend) are
deleted.

### 2.2 B-qual: the row walk

```
for (id, r) in ast.written_refs.iter():
    match r.role:                       # exhaustive, no wildcard arm
        Redecl | SpecTarget | Elaborated  -> declarative(id, r)
        Nns | Expr | Member | Type | Template | Base | MemInit | UsingDecl
        | UsingDirective | NamespaceAlias | Concept | Designator | Operator
        | UdSuffix | Label               -> not a binding: a reference (design 195-K)
```

The match has no `_` arm: a role added in Kiln stops Slip's build until it is classed.

`declarative(id, r)`:

1. **Qualifier tokens.** Follow `r.qualifier.link()` through `QualLink::Entry`. Collect
   each component whose `entity` is a namespace on the `--from` chain. They count only
   if one of them is the `--from` namespace itself (for `--from a::legacy`, `a::other::f`
   is not bound through `--from`). A component with `REF_INEXACT` or a `range_fault` is
   `Outside`.
2. **Opening.** The root `--from` opening that lexically encloses `r.enclosing` (walk
   `lexical_ctx`; `r.enclosing` may be the opening itself), if any, and the row's entity
   is under `--from`.
3. No qualifier token and no opening: the row is not bound by this text. Skip it.
4. **Class.** `Rebuilt` if any qualifier token is rebuilt-spelled or the opening's class
   is `RebuiltRoot`. Else `Uneditable` if any qualifier token is not a plain owned file
   token (WP-249's K2 consumes this; nothing in WP-254 does). Else `Editable`.
5. **Held entities**, when the class is `Rebuilt`:
   - (a) `r.entity`, if present and under `--from`: its entity and its
     `namespace_scope_unit`;
   - (b) every qualifier component that is not a namespace and whose entity is under
     `--from` (a class, a class template, an alias): its `namespace_scope_unit`;
   - (c) for a `SpecTarget` row only: each declaration in `refs.holders(id)` for which
     `spec_info` or `partial_spec_info` names `r.entity` as its template. This marks the
     specialization itself, so the report lists the declaration the generated file
     writes. Soundness never rests on (c): (a) holds the primary and S7 brings every
     specialization with it.
   A `Rebuilt` row with an empty held set is counted (`m4.own.bqual_unattributed`); it
   names nothing under `--from` (a diagnosed declarator).

What Kiln records, at the pin **(run)**; full output in `probes/kiln_rows_probe.out`:

| written text | row | `entity` | `enclosing` | held |
|---|---|---|---|---|
| `int legacy::q() {}` | redecl | `q` (first declaration) | the definition | `q` |
| `template int legacy::kf<int>(int);` (also deduced, `extern`, variable) | spec-target | the template `kf` | **the translation unit** | `kf` |
| `template struct legacy::KT<int>;` | spec-target | `KT` | the instantiated record | `KT` |
| `template int legacy::KT<long>::m();` | spec-target | `m` | the translation unit | `KT` (a and b) |
| `template <> struct legacy::KT<char> {};`, partial, function, member template | spec-target | the primary | the specialization | the primary, and the specialization by (c) |
| `friend int legacy::fr(int);` in a class, a class template, `::legacy::` | elaborated | `fr` | the `Friend` | `fr` |
| `friend struct legacy::S;` | elaborated | `S` | **the befriending class** | `S` |
| `friend int legacy::S::m();` | elaborated | `m` | the `Friend` | `S` |
| `template <class T> struct G { friend int legacy::KT<T>::m(); };` | elaborated, `REF_DEPENDENT` | **none** | the `Friend` | `KT`, by (b) |
| `int legacy::S::m() {}`, `int legacy::S::sm = 1;`, `struct legacy::X {}`, `enum class legacy::E : int {}`, `int legacy::v = 1;` | redecl | the first declaration | the redeclaration | its unit |
| `namespace legacy { template int kf<int>(int); }` | spec-target, no qualifier | `kf` | **the opening** | by the opening |
| `int L::q() {}` with `namespace L = legacy;` | redecl | `q` | the definition | none: `L`'s entity is the alias |
| `using namespace legacy; int S::m() {}` | redecl | `m` | the definition | none: no `--from` component |
| `struct legacy::S *p;` | (role `Type`) | | | not declarative |

Three rows show why a walk from declarations cannot be complete: an explicit
instantiation's row is held by the translation unit, a friend class's by the befriending
class, a dependent friend's has no entity. The row walk needs none of them.

**The alias and the using-directive rows are not B-qual, on purpose.** Their first
component is a reference, and whether the untouched text stays right depends on what the
requalifier does with that reference: `cxx/d07`, where retargeting the owned alias makes
the rebuilt `int L::q() {}` compile unchanged. Holding `q` there would over-hold. They
are K2's rows (WP-249); until it lands they fail closed at verify, as today.

clang-19 (`cxx/results.txt`; `post_move` leaves rebuilt text untouched):

| case | shape | `post_move` | `post_stay` |
|---|---|---|---|
| d01 (3 variants) | qualified friend in a rebuilt class | rejected: `use of undeclared identifier 'legacy'` | compiles |
| d02, d02b, d02c | function, class, `extern` explicit instantiation at TU scope in `gen` | rejected, same | compiles |
| d03 | unqualified instantiations inside a rebuilt root, templates in an owned opening | rejected: `explicit instantiation of 'kf' does not refer to …` | compiles |
| d06 | `gen/frag.inc`: `int legacy::S::m() {}` included **inside an owned opening** | rejected: `use of undeclared identifier 'legacy'` | compiles |
| d08, d09, d09b | dependent friend member, friend class, dependent friend function template | rejected | compiles |
| d10 | unqualified friend in a rebuilt root, entity declared in an owned opening | rejected: `'secret' is a private member` (the friend now names another function) | compiles |

The unit at `3031b0aac` **(run)**: d03 and d10 are held already (the declaration loop
sees them). d06, d08 and d09 are **not** held: `S` and `KT` move and clang rejects the
post. They fail closed at verify today; they are the same class as MF-1 and round 3
closes them with it.

**d06 is why step 2 is a union and not 254r's "B-qual only outside an opening".** Inside
an owned opening the opening's token is editable, but the rebuilt fragment's own
`legacy::` is not. A stay leaves every byte right; a move needs every binding token
editable. That is 254r's own asymmetry, applied to both sources at once.

### 2.3 The opening class: the complete table (MF-2)

**Where 254r fell through.** Before fix round 2, bit 5 asked "does the opening's
expansion file class as rebuilt". 254r replaced that with "is the name token
rebuilt-spelled", which is right for c11 (a rebuilt macro in an owned file) and dropped
the old disjunct. `plan_blocks` kept it: `match file_cache.class(open_file)` sends every
opening that lies in a rebuilt file to `check_rebuilt_root_h` **(read:
`blocks.rs:540-560`)**. An opening in the plan's set and not in the fact's set has
movers the stay set never held, and H aborts. 254r's row 3 then promised a `macro_body`
refusal, but the only emitter of that refusal is the owned-file arm, which an opening in
a rebuilt file never reaches. §1.3 of 254r had no row with "lies in a rebuilt file, name
not rebuilt text".

**The rule.** One function, `Bindings::opening_class(root) -> OpeningClass`, from two
total inputs:

- `N` = `decide` over the name token of each opening on the `--from` chain:
  `Rebuilt` (any token rebuilt-spelled), `Editable` (every token a plain owned file
  token), `Uneditable` (anything else, `Outside` included).
- `W` = the class of the file the opening lies in: the expansion file of the opening's
  start (`decl_extents` `full.lo` through `SourceManager::expansion_loc`; this is P1's
  reading, and it is the right one: it is the file whose bytes hold the opening or the
  macro call that writes it). `Owned`, `Rebuilt`, `ReadOnly` (unlisted included), or
  `NoFile`.

| N \ W | `Owned` | `Rebuilt` | `ReadOnly`, `NoFile` |
|---|---|---|---|
| `Rebuilt` | **RebuiltRoot** (c11: a rebuilt macro writes the name) | **RebuiltRoot** (the plain generated opening) | **RebuiltRoot** |
| `Editable` | **Owned(Editable)**: planned, renamed or split (Q2's keyword-only opening is here) | **RebuiltRoot** (the name arrives by an `#include` of an owned file inside the opening; the braces are rebuilt text) | **Foreign** |
| `Uneditable` | **Owned(Uneditable)**: the existing `macro_body` block refusal | **RebuiltRoot** (MF-2: `namespace LNAME {` in `gen`, `LNAME` from an owned or read-only macro) | **Foreign** |

- **RebuiltRoot**: Slip edits no byte of it. Every unit in it has bit 5; under
  `Derived::Unwired` they stay `S1g`; `check_rebuilt_root_h` runs on it.
- **Owned(·)**: today's owned path, unchanged.
- **Foreign**: not planned and not `S1g`. Its units are P1's: a unit there is a
  dependency by inclusion **(run:** an owned fragment included inside a read-only
  opening is `S1Dependency`**)**. Unchanged; one test pins it.
  *(Amendment, WP-271: corrected — an owned fragment included inside a read-only
  opening fails closed with `unit_unknown` (SF-G2: an owned unit recorded as no member
  of any opening, whether or not the read-only file also declares it), not
  `S1Dependency`; pinned by `own_g_readonly_file_opening_owned_fragment_fails_closed`.)*

The fact (`rebuilt_root_units`, the declaration loop), `check_rebuilt_root_h` and
`plan_blocks` all `match` on this one enum. `plan_blocks` no longer matches on
`file_cache.class(open_file)`; the pair `binding == Rebuilt` / file class is gone. A case
cannot be in the plan's set and outside the fact's, because there is one set.

**S1g, not a refusal, for RebuiltRoot by `W`.** The findings suggest
`…_refuses_macro_body`. The decision is `S1g` and no refusal, for three reasons:

- 254r's own precedence is S1 > S1g > refusal, and its own class E says a stay that
  follows from the lists is decided at the fold, never found by a refusal. "The opening
  lies in a file the user listed as rebuilt" follows from the lists alone.
- A refusal is a claim about an edit Slip wanted and could not make. Slip wants no edit
  here: the stay image compiles with `gen` untouched (`cxx/d04`, both macro owners).
- The move is not merely rejected, it is silently wrong: `cxx/d04` `post_move` compiles
  every file and fails only at link (`acme::h2` defined, `legacy::h2` declared in `gen`
  and never defined). It must be a hold the fold makes, not a discovery.

The macro that names the opening becomes the user's problem when derived edits are
wired: the hold is released, the opening is planned as an owned one, and row
`Owned(Uneditable)` gives `macro_body`, marked generated. That belongs to the
derived-edits unit, not to WP-254.

Before fix round 2 the driver also printed a named refusal for the two 254b driver
shapes. That was `stay_not_honoured` on the owned mixed block in `a.cpp`, not
`macro_body`; it returns by itself once `g` is `S1g` again.

## 3. One derivation of a member's units (SF-4)

The reviewer is right that F2 is half met. `members.rs` derives "the unit keys the text
of member `m` writes" in six places **(read)**: `collect_subtree_units` (line 2501), the
Pass 3a include arm (514), the Pass 3a direct arm (564), the Pass 3b foreign arm (690),
the Pass 3b direct arm (812 to 870) and the Pass 3b include arm (875). Each repeats:
`namespace_scope_unit` → `unit_key_why` → the anonymous-union objects → the content key
→ `writes_shadows` → `shadow_units`. The copies differ (two omit shadows, one omits the
content key), which today changes nothing only because of what an explicit instantiation
can be.

**Decision: one derivation, two traversals.**

- **One derivation.** `member_units(ctx, m, kind, using_enum) -> MemberUnits { key:
  Result<Digest, Option<String>>, unit, unnamed: Vec<(UnnamedKey, DeclId, KeyKind)>,
  shadows: Vec<(Digest, DeclId)>, shadow_keyless: Vec<(DeclId, Option<String>)> }`.
  It is the body of `collect_subtree_units`'s inner arm, moved. All six sites call it.
  Each site keeps only what is its own: where the text is (a span, an `#include` line, a
  foreign home), barriers, `elaborated`. **Deleted:** the five inline copies in `collect`
  (the ranges above), and `anon_union_object_keys` / `unnamed_content_key` as separate
  entry points if nothing else calls them.
- **Two traversals, and why that is sound.** The owned traversal answers "which unit
  keys does each span of this file write": it needs spans, include directives, macro
  barriers and foreign homes, because Slip edits there. The rebuilt traversal answers
  "which unit keys does this opening write at all": Slip edits nothing, so there are no
  positions. The second is the first with the positions forgotten. They cannot disagree
  about what a member writes, because both ask `member_units`. They can disagree only
  about **which declarations are members**, and that is what the differential test
  checks.
- **The guard.** `own_g_rebuilt_root_kept_equals_owned_all_stayers_kept` becomes a
  matrix: each construct of 254r §3.2 × each placement (directly in the opening; in a
  nested namespace; in an unnamed namespace; in a linkage specification; in a file
  included inside the opening; in a nested opening written by one macro call; as an
  explicit instantiation of a template from another opening). Same text once as a
  rebuilt root and once as an owned all-pinned opening: equal `kept` and `local_kept`,
  except the `using enum` keys, which the test names.
- **Behaviour.** The move is behaviour-preserving by construction (an explicit
  instantiation is never a using-declaration, a content-keyed unit or an anonymous
  union's unit, so the arms that omitted those calls get empty results). **Stop rule:**
  if any existing test's expected output changes, stop and report; do not adjust the
  test.

`blocks.rs` `collect_block_movers_filtered` is a third walk of an opening, at plan time,
used by H. It is not rewritten in this round. One test pins it against the enumerator
(§6, T-B2). If the two sets differ on that fixture, that is a finding to report.

## 4. `spelled_class` and Kiln main

`PpRecord::spelled_in(sm, loc) -> SpelledIn { File, Arg, Body(def, loc), Made(def, kind),
Outside }` is on Kiln `origin/main` (WP-4183). Slip's pin `647e2d61f` does not have it.
When the pin holds it, `spelled_class` becomes a map over it: `File` → tier 0, `Arg` →
tier 1, `Body` → tier 2, `Made(def, Paste)` → the class of `def.hash`, tier 3,
`Made(_, other)` and `Outside` → `Outside`. Mutants M16 and M18 must still die. This is
item R7, done only if the pin already moved when the round starts; otherwise it rides the
next pin-move package.

## 5. Corrected text for Q2

**254r §1.3, last paragraph, replace "A rebuilt macro that spells only `namespace` or
`{` … cannot write" with:**

> A macro that spells only the `namespace` keyword (also `inline namespace`, or
> `namespace` with attributes), whichever file defines it, does not bind anything: the
> binding token is the name. When the name is a plain token of an owned file the opening
> is `Owned(Editable)`: it is renamed, or split, like any other owned opening, and the
> keyword's macro is untouched. clang-19 accepts the renamed image (`cxx/d05`, two
> shapes; review 254c proved ten). What a `{` or `}` that comes from a macro means is
> the block renderer's question when it must split the opening (a brace it cannot write
> around); it is not an ownership question and this unit does not answer it.

**254r §7.1, replace the bullet `own_g_rebuilt_macro_keyword_only_opening_refuses_macro_body` with:**

> - `own_g_rebuilt_macro_keyword_only_opening_is_owned_binding` (name token owned,
>   `namespace` from a rebuilt macro: the unit moves, no refusal, `gen` byte-identical,
>   the post verifies; variants `inline namespace`, an attribute, the macro reached by
>   `-include`, a read-only macro).

`spec/migrate.md` §4.3 gets the same sentence in place of its keyword-only clause, and
§2.2 bit 5 the text of §6 R6 below.

## 6. Fix round 3 contract

Kiln is mutable: a missing or wrong Kiln record is a Kiln request with its repro, never a
patch in Slip. No second reader: nothing in this round looks at bytes to decide where a
token is. Every finding's reproduction lands as a permanent non-`zz` test. Each item
names its class; the implementer runs the listed variants plus its own and lists them in
the handback.

Order: R1 (alone in `slip_cli`/`slip_model`), then R2, R3, R4 (all touch
`ownership.rs`), then R5, R6. R7 only if the pin allows.

**R1 (class D): the key in the shard.** §1.2 to §1.4. `made_by` section and its worker
write; `survey_key::valid`; `KeyedShards`; the meta, `SurveyMeta`, `FACT_EXTRACTOR_EPOCH`
and the three FR2 meta tests deleted. Handback: the table of §1.5 re-checked line by line.

- Tests (`crates/slip_cli/tests/migrate_survey.rs` unless said):
  - `survey_store_partial_remap_does_not_reuse_other_binary_shards` (the reviewer's
    repro: seed, re-stamp the shards as another binary, map `--only a.cpp`, full run;
    (S1, S1g) = (0, 2)).
  - `survey_store_interrupted_remap_does_not_reuse_other_binary_shards` (half the
    shards re-stamped, no other trace).
  - `survey_store_key_matrix`: a three-observer store; for each key part (tool; files;
    `--from`; `--to`; one input's content; a negative that now exists; a missing blob;
    status not `Ok`; `made_by`, `facts`, `owned_lists`, `digests` absent) × the poisoned
    observer (first, middle, last): the run re-maps, and its report equals a cold store's
    byte for byte.
  - `survey_store_ignores_meta_file` (absent, FR2's format with a matching digest,
    garbage: same behaviour; the file is gone afterwards).
  - `survey_store_same_key_reuses` (the positive control: no map run record is added).
  - unit, `slip_cli` lib: `keyed_shards_open_only_expected_id` (the file at an address
    is swapped after the decision: the observer is unparsed);
    `made_by_round_trips`; `made_by_is_the_running_image`.
  - unit: `survey_map_with_other_worker_binary_is_an_error` (a summary whose shards carry
    another tool).
- Mutants: **M20** `valid` drops the tool comparison; **M21** `valid` drops the files
  comparison; **M22** `KeyedShards::open` ignores the expected id; **M23** the worker
  omits `made_by` (the positive control must then fail to reuse).

**R2 (class A/E): B-qual from rows.** §2.1, §2.2. `bound_rows`, `rebuilt_bound`; delete
`of_decl`, `qualifier_tokens`, the holder list. Tests in `wp254_own_g::cases`
(`relocate_render`, also through `relocate_render_verify`); each asserts the reasons,
that the rebuilt file is byte-identical, `verified` under `Unwired`, and that `Wired`
releases the hold:

- `own_g_rebuilt_qualified_friend_stays_s1g` (the reviewer's three `gen/f.h` variants),
  and variants `…_friend_class_…`, `…_friend_member_…`, `…_dependent_friend_member_…`,
  `…_friend_template_specialization_…`, each also with the friend written by a rebuilt
  macro expanded in owned code.
- `own_g_rebuilt_fn_template_explicit_instantiation_stays_s1g` (the reviewer's repro),
  and variants: deduced arguments, `extern template`, a variable template, a class
  template, a member of a class template.
- `own_g_rebuilt_unqualified_instantiation_in_rebuilt_root_stays_s1g` (d03; passes
  today, pinned).
- `own_g_rebuilt_fragment_qualified_through_from_in_owned_opening_stays_s1g` (d06: `S`
  stays, `mv` moves, the owned block splits).
- `own_g_alias_qualified_definition_is_not_bqual` (d07: no `S1g`; the run fails closed
  or is refused, never accepted with a broken post) and
  `own_g_using_directive_found_qualifier_is_not_bqual`.
- The existing FR2 tests (c01 to c11, the TU-scope specialisation and instantiation
  tests) pass unchanged. A reasons list may gain `S1gGenerated` on a primary template;
  that is the only allowed change, and the handback lists each.
- SF-5, landed here: `own_g_arg_through_two_rebuilt_macros_spelled_at_spelling` and
  `own_g_two_component_from_mixed_binding_stays_s1g` (the findings call it `…_refuses`;
  the asserted answer is `S1g`, so the name says so).
- Mutants: **M24** the role match drops `Elaborated`; **M25** drops `SpecTarget`;
  **M26** held set drops rule (b); **M27** the walk skips a row whose `enclosing` is not
  under `--from` (a declaration filter put back); **M28** a row inside an owned opening
  ignores its qualifier tokens; M16, M18, M19 again, killed by non-`zz` tests.

**R3 (class E): one opening class.** §2.3. `OpeningClass`; the fact, H and `plan_blocks`
match on it. Tests:

- `own_g_rebuilt_file_opening_named_by_owned_macro_stays_s1g` and
  `own_g_rebuilt_file_opening_named_by_readonly_macro_stays_s1g` (the reviewer's
  `…name_from_other_macro` repro: `h2` is `[S1gGenerated]`, no fold error, the plan
  succeeds, the post verifies and compiles).
- `own_g_drv_owned_macro_opens_rebuilt_root` and
  `own_g_drv_owned_macro_shared_with_rebuilt_root_movers_only` (the two 254b driver
  probes, through the real pipeline: no `h_violation`, the post compiles).
- `own_g_opening_class_table`: one fixture per cell of §2.3's table (nine cells; the
  `NoFile` column by a unit test on the function), asserting the class and the unit's
  reasons.
- `own_g_readonly_file_opening_owned_fragment_is_s1` (Foreign, pinned). *(Amended, WP-271:
  fail-closed `unit_unknown`, SF-G2; landed as
  `own_g_readonly_file_opening_owned_fragment_fails_closed`.)*
- `own_g_rebuilt_macro_keyword_only_opening_is_owned_binding` with §5's variants.
- Mutants: **M29** drop the `W == Rebuilt` arm (the MF-2 tests abort); **M30**
  `plan_blocks` treats a RebuiltRoot-by-`W` as owned (a claim lands in a rebuilt file).

**R4 (class B): `member_units`.** §3. Tests:

- T-B1: `own_g_rebuilt_root_kept_equals_owned_all_stayers_kept` as the matrix of §3.
- T-B2: `own_g_h_check_units_equal_rebuilt_root_units` (on the c12 fixture, the owned
  keyed units `collect_block_movers_filtered` walks equal those of `rebuilt_root_units`).
- Mutant: **M31** `member_units` drops the anonymous-union objects (must die at a test
  for each of the six call sites; the handback names the killing test per site); M12 and
  M15 again.

**R5: nothing else in `fold.rs`.** The fold is not changed by this round. If R2 or R3
needs a fold change, stop and report.

**R6: spec and docs.** `spec/migrate.md`: §2.2 bit 5 ("set when the declaration lies in
a rebuilt root, or a declarative written name of the entity is qualified through `--from`
with a rebuilt-spelled chain component; a rebuilt root is a root `--from` opening whose
name token is rebuilt-spelled or which lies in a rebuilt file"), §4.3 S1g (the same, and
§5's keyword sentence), the H-M paragraph (one opening class), §10 (the reuse rule R, no
meta, `made_by`). `spec/model.md` §8: the `made_by` section. `spec/edits.md` §2.1. This
note lands as `docs/design/notes/254r2-own-g.md` with `cxx/` as `254r2-cxx/`.

**R7 (only if the pin holds Kiln WP-4183):** §4.

**Stop rules.** Stop and report, do not patch, if: a declarative shape under `--from`
has no row, or a row has no usable range; R4 changes an existing expectation; the fold
needs a change; T-B2 shows two different sets.

## 7. Kiln

### 7.1 Records read (all present at the pin)

- Openings: `Ast::namespace_def(d).name`; `decl_extents` (`full`);
  `SourceManager::expansion_loc`, `offset_of`.
- Declarative rows: `Ast::written_refs` (`iter`, `get`, `holders`); `WrittenRef.role`,
  `.entity`, `.qualifier`, `.enclosing`, `.range`, `.flags`; `RefRole::{Redecl,
  SpecTarget, Elaborated, Nns}`; `QualLink`; `REF_INEXACT`; `range_fault`.
- Specializations, for rule (c) only: `Ast::spec_info`, `Ast::partial_spec_info`.
- Spelling: `SourceManager::spelling_loc`, `PpRecord::origin`, `exp`, `def`
  (`Definition.source`, `.hash`); on Kiln main, `PpRecord::spelled_in`.
- Not read: `Ast::decl_qualifier`, `Ast::explicit_inst_qualifiers`. Both are keyed by a
  declaration and carry an `NnsId` with no token range; the written-ref table has the
  range, the entity and the chain for every shape, in one walk.

### 7.2 Request KR-254r2-1 (non-blocking; no design part). Text to send:

> **Declarative written-ref rows: a completeness contract, and the declaration a row
> names.** Slip's namespace migration decides whether a declaration can move from the
> rows of role `redecl`, `spec-target` and `elaborated` alone (it walks the table, not
> the declarations). Two asks.
>
> 1. **Contract (spec/ast.md §18.4) and a Kiln test.** Every declarator-id,
>    class-head-name, enum-head-name, friend declarator, explicit or partial
>    specialization and explicit instantiation that redeclares or targets an existing
>    entity has exactly one row of role `redecl`, `spec-target` or `elaborated`, whose
>    `qualifier` is the entry of the last component of its nested-name-specifier (or none
>    when unqualified). In particular: every declaration with `Ast::decl_qualifier(d)`
>    other than a using-declaration, and every `Ast::explicit_inst_qualifiers` entry, has
>    such a row. At `647e2d61f` this holds for the 40 shapes below (one row each); we ask
>    that it be stated and tested in Kiln, as a differential between the two qualifier
>    records and the table.
>
>    Shapes checked (each against `namespace legacy { … }`): `int legacy::q() {}`;
>    `template int legacy::kf<int>(int);`, deduced, `extern template`, a variable
>    template, `template struct legacy::KT<int>;`, `template int legacy::KT<long>::m();`;
>    explicit and partial class specializations, a function specialization, a member
>    template specialization; `friend int legacy::fr(int);` in a class, in a class
>    template and as `::legacy::fr`; `friend struct legacy::S;`;
>    `friend int legacy::S::m();`; dependent `friend int legacy::KT<T>::m();`,
>    `friend int legacy::fr(T);`, `friend int legacy::kf<T>(T);`; a friend template and a
>    friend template specialization; out-of-line member, member of a class template,
>    static data member, class-head, nested class-head, enum-head, variable; the same
>    through a namespace alias and through a using-directive; the unqualified forms
>    inside `namespace legacy { }`.
>
> 2. **Record: `WrittenRefs::declared(id) -> Option<DeclId>`.** For a row of one of the
>    three roles, the declaration whose name the row is: the redeclaration, the explicit
>    or partial specialization, the `Friend` declaration, and for an explicit
>    instantiation the specialization it instantiates (the key of
>    `explicit_inst_qualifiers`). Today `enclosing` is the innermost *containing*
>    declaration, which is the translation unit for
>    `template int legacy::kf<int>(int);`, the befriending class for
>    `friend struct legacy::S;`, and the namespace opening for an unqualified
>    instantiation inside it. Slip would use `declared` to name the generated
>    declaration in its report and as the pin of a declarator refusal; until then it
>    joins `holders(id)` with `spec_info` for specializations only, and nothing rests on
>    that join for correctness.
>
> Also noted, no action asked: a dependent qualified friend member
> (`template <class T> struct G { friend int legacy::KT<T>::m(); };`) has a row with
> `entity == None` and `REF_DEPENDENT`. Slip holds the class its qualifier names. If
> Kiln can name the member's pattern there, say so and we will use it.

### 7.3 KR-254r-1 (`spelled_in`)

Landed on Kiln main as WP-4183. Nothing to send. Slip adopts it with the pin (§4).

## 8. Bug classes this round closes, and the invariant for each

Rule (b) judges the next round against this table.

| class | this round's instances | invariant that closes it | proof in the round |
|---|---|---|---|
| **D. A cache key that does not cover its producer.** | WA-1 (`tool`); the same hole for `files_id` | **A shard is read under a key only if that key is recorded inside the shard by the process that wrote it, and the fold opens shards only by content id.** No store-level record is consulted for reuse. | `survey_store_key_matrix` (every key part × every position, equal to a cold run); `survey_store_ignores_meta_file`; `keyed_shards_open_only_expected_id`; M20 to M23 |
| **A/E for B-qual. A binding found by walking declarations.** | MF-1, SF-3, FU; d06, d08, d09 (new) | **B-qual visits every row of Kiln's written-ref table once, classed by an exhaustive match on `RefRole`; the held entity comes from the row and its qualifier chain; no declaration is consulted to decide whether a row is seen.** | the row table of §2.2 as tests; M24 to M28; no `of_decl`/`qualifier_tokens` in the tree |
| **E for openings. Two predicates for "not Slip's to edit".** | MF-2 | **One total function `opening_class` over (N, W); the fact, the H check and the block planner match on its result and on nothing else.** | `own_g_opening_class_table` (every cell); M29, M30; no `file_cache.class(open_file)` match in `plan_blocks` |
| **B. The units a member writes derived in more than one place.** | SF-4 | **`member_units` is the only code that turns a member declaration into unit keys.** The two traversals differ only in which declarations they visit; the matrix differential pins that. | T-B1, T-B2; M31 per call site |
| **C** | none new | 254r's invariant stands (the fold decides nothing about a key); the fold is untouched (R5). | M12, M15 again |

Not claimed closed, and why:

- **Class A for references.** A qualifier whose first component is an alias or is found
  through a using-directive is a reference. K2 (WP-249) owns it. Until then these fail
  closed at verify; two tests pin that they are never accepted.
- **`derived: Wired`.** A RebuiltRoot by `W` with an uneditable name must become a
  `macro_body` refusal there. The derived-edits unit owns it.
- **Store residuals 1 to 3** of §1.5.

## 9. What must not be built

- No meta file, epoch constant, source hash or override flag for the store key; no key
  passed from the coordinator to a worker.
- No per-observer re-map in this round, and no `made_by` on shards without facts.
- No walk from declarations to "their" rows: no holder list, no `decl_qualifier` or
  `explicit_inst_qualifiers` lookup per declaration, no matching of a row to a
  declaration by location or name. Rule (c) is the one join, and it is precision only.
- No resolving of a namespace alias or a using-directive in Slip to decide a binding.
- No `macro_body` refusal for an opening that lies in a rebuilt file under `Unwired`, and
  no H check that asks a different question from the fact.
- No reading of bytes to find a name, a brace or a keyword; no second reader.
- No change to verify, to the fold's stay rules or its kept export, or to P1.
- No rewrite of `collect_block_movers_filtered` or of Pass 3a's traversal; only the
  derivation moves.
- No handling of macro-written braces (pre-existing item 3), of the wp222 oracle's stale
  reading (item 6), of N1, or of the kept namespace alias that names `--from` (verify's):
  each is its own unit.
