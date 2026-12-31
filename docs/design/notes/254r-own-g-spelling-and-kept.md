# Design 254r: which file writes a declaration, and one derivation of `kept`

> The class of rebuilt files was removed by WP-1021; what this design says of
> rebuilt roots and of `S1g` is no longer in force. One derivation of `kept`
> stays. A file is now owned or read-only (`spec/edits.md` §2.1).

Fable revisit of WP-254 (OWN-G), trigger (a): a wrong answer in two review rounds
running (WA1 stale store, WA-A rebuilt macro). Unit head read: `origin/wp/254-own-g`
`a21995ba2`. Kiln read at `origin/main` `0873055eb`. C++ proofs:
`docs/design/notes/254r-cxx/` (`gen_cases.py` writes the
cases and checks every image with `/usr/bin/clang++-19 -std=c++20 -fsyntax-only`;
`results.txt` holds the verdicts; 0 unexpected). Nothing was built or run with cargo;
statements about Slip's behaviour come from reading the code and the two review
reports, and are marked where they must be confirmed by the fix round.

Lists in every example: owned `.`, rebuilt `gen`, read-only `dep`;
`relocate legacy => ::acme`.

## 0. The answer in ten lines

1. Two questions were being answered by one function. **Whose entity is it** (S1)
   stays verify §2.1's lies-in rule, unchanged. **Can the text that binds it to
   `legacy` be rewritten** is new, and is answered from the *spelling* of the
   declaration's **binding tokens**, never from an expansion location.
2. Binding tokens: the name component(s) of the `--from` root in the opening the
   declaration is lexically in, or, for a declaration in no from-opening, the
   `--from` component(s) of its declarator's qualifier.
3. Any binding token spelled in a rebuilt file (a file token there, a token of a
   macro body defined there, or a token pasted by a macro defined there): **S1g**.
   Otherwise, any binding token that is not a plain token of an owned file:
   a **named refusal** (existing `macro_body` for openings; K2's
   `macro_body`/`crossing`/`not_owned` for declarators, WP-249). Otherwise it moves.
   Precedence when classes mix: S1 > S1g > refusal > moves. Staying is always safe;
   moving needs every binding token editable.
4. Kiln main already answers it: `SourceManager::spelling_loc` for every token that
   is not made, `PpRecord::origin` → `Origin::Made{exp}` → `exp(e).def` → `def(d)`
   for a pasted one. No blocking Kiln request. One small non-blocking request
   (`spelled_in`) so Slip has one reader of `Origin` instead of three.
5. `kept`: verify is the oracle, the fold is the claimant, and they stay two
   independent checks of one rule (verify §9.2 members). The defect is on the
   claimant side only: it has **two enumerators** of an opening's units and it
   **decides about keys** (`non_unit_in_rebuilt`, `fit`). Fix: one enumerator
   (`members.rs::collect_subtree_units`) for owned and rebuilt openings; the fold
   exports every non-dependency key whose text stays; `cover()` and verify decide.
6. Cache key: the content digest of the running `slip` binary in `SurveyMeta`
   (`tool_digest`), as `census.rs` does. Not a source hash.
7. N1 is not the WA-A class. It is the same class as SF-B (the claimant withholds
   a key verify counts). Separate small unit, after WP-254.

## 1. Which file writes a declaration

### 1.1 Why the unit kept failing here

`in_rebuilt_from_opening` (`ownership.rs:44`) asks `FileCache::loc_class`, and
`loc_class` (`relocate/mod.rs:692`) begins with
`let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };`. So a
declaration is classed by where its macro was *used*. That is the right reading for
one question (verify §2.1, "lies in": per inclusion, by expansion file) and the wrong
one for the other (migrate §10 N3: what can be rewritten is decided by the spelling
file). WA-A is the second question answered with the first one's function.

The two questions, kept apart from here on:

- **P1, whose entity (S1, `dependency`).** verify §2.1, unchanged: a declaration lies
  in the file of its expansion location, per inclusion; it is a dependency's if its
  name token is spelled in a read-only file; a pasted name is decided by expansion
  location alone; a rebuilt file answers as owned; unlisted is read-only (and an
  input error for a declaring file unless `--unlisted-readonly`, OWN-G2).
- **P2, can its binding be rewritten (S1g, refusals).** New rule below.

P2 cannot be "the class of the name token" either: a generated fragment
(`#include "gen/x.inc"` or `DECL_Q` from a rebuilt macro) inside an **owned** opening
must keep moving with the owned block (design 09 §10 row 1; LLVM's TableGen `.inc`
files inside `namespace llvm {` are exactly this). What binds such a declaration to
`legacy` is the owned opening, and that text is editable. Proof:
`cxx/c07c_rebuilt_paste_makes_name_in_owned_opening/post_move` compiles.

### 1.2 The rule

**Binding tokens `B(d)` of a declaration `d`:**

- (B-open) `d` is lexically inside a namespace opening under `--from`: the name
  token(s) of the from-root opening that encloses it, one per component of `--from`
  (for `--from a::legacy` written `namespace a::legacy {` or as two nested
  openings: the tokens `a` and `legacy`). Source: `NamespaceDef.name` of each
  opening on the from chain (`kiln_ast::decl_extents`).
- (B-qual) `d` is in no from-opening and its declarator-id (or class-head,
  enum-head, specialization target, explicit-instantiation target) is qualified
  through `--from`: the token(s) of the qualifier's components that name namespaces
  on the from chain. Source: the written-ref row of the declarator
  (`RefRole::Redecl` / `SpecTarget`, and `explicit_inst_qualifiers` for explicit
  instantiations) and its `RefQualifier` chain to the `Nns` rows whose entity is a
  from-chain namespace; each row's `range`.
- Otherwise `B(d)` is empty and P2 does not apply (the declaration is not under
  `--from`).

Every other name written in the declaration (types of the signature, default
arguments, the body) is a **reference**, not a binding. References are 195-K rows
and K2's refusals (WP-249, SF2); this rule does not touch them.

**Spelling class of one token `t`** (one function, `spelled_class`, §1.4):

| what Kiln says about `t` | class |
|---|---|
| file token, or macro-body token, or macro-argument token: `sm.spelling_loc(t)` is a location in file `F` | the list class of `F` by its own path (owned / rebuilt / read-only; unlisted = read-only) and its tier (file token = tier 0; argument = tier 1; body = tier 2) |
| made by `##` (`Origin::Made{exp: Some(e), kind: Paste}`) | the list class of the file of `def(exp(e).def).hash`, tier 3 ("made by a macro of that file") |
| `Origin::Made` of any other kind, `exp: None`, `Origin::Imported`, `Origin::Unknown`, a definition whose `DefSource` is `Builtin`/`Predefined`/`CommandLine`/`Restored`, a row with `REF_INEXACT` or a `range_fault` | `Outside` (no listed file wrote it) |

A macro has no class of its own: it belongs to the file where its `#define` is
spelled, however that file was reached. A file reached through `-include` is that
file (`DefSource::ForcedInclude` still has a `hash` in a real file).

**Decision for `d`** (first match wins):

1. P1 says dependency → **S1** (unchanged).
2. Some token of `B(d)` has class rebuilt (any tier) → **S1g**. For B-open this
   marks the opening a rebuilt opening and every unit in it gets `rebuilt_opening`
   (bit 5), exactly as a root opening written in a rebuilt file does today.
3. Some token of `B(d)` is not (owned, tier 0) → **named refusal**, no move:
   - B-open: the block refusal `macro_body` that exists today (the reviewer
     confirmed owned-macro openings already converge there).
   - B-qual: the K2 arm of design 195-K (WP-249) on the declarator's `Redecl` row:
     `refuse(macro_body)` for an owned macro body, `refuse(crossing)` for a macro
     argument or a pasted token, `refuse(not_owned)` for read-only or `Outside`;
     the pin it names is the declared unit. A pin (S6) resolves it.
4. Otherwise `d` moves.

**Mixed classes.** The rule above is the whole answer: S1 > S1g > refusal > moves.
It is not a guess, because of one asymmetry: *a stay leaves every byte of the
declaration as it was, so it is correct whatever wrote the bytes; a move is correct
only if every binding token can be rewritten.* So one rebuilt binding token is
enough to stay (the generator must act first), one uneditable non-rebuilt binding
token is enough to refuse, and only all-editable moves.

**Why S1g and not a refusal for rebuilt.** A stay that follows from the user's lists
alone is decided at the fold from facts; it is never discovered by a refusal. The
user already said "these files are regenerated"; a refusal would make them pin every
generated definition by hand and the pins would be wrong once derived edits are
wired. Under `derived: Wired` the same fact releases the hold, as for every S1g.

**Why a refusal and not S1 for read-only macros that only supply the qualifier.**
verify §2.1: "the name token's spelling decides, not the spelling of the whole
declaration". `int LNS q() {}` with `LNS` from `dep/` declares the user's own `q`;
calling it a dependency would silently keep an owned entity in `legacy` forever and
verify would count it as stale. The user must choose (pin it, or stop using the
dependency's macro), so it is a refusal that names the macro.

### 1.3 The shapes (clang-19 verdicts in `cxx/results.txt`)

`post_move` = the declaration moves and rebuilt/read-only text is untouched.
`post_stay` = it stays (`namespace legacy { int q(); } namespace acme { int mv(); }`).

| # | shape | binding token | answer | clang-19 |
|---|---|---|---|---|
| c01 | `gen`: `#define DEF_Q int legacy::q() { return 1; }`, owned `DEF_Q` (WA-A) | `legacy`, rebuilt body | **S1g** | post_move rejected (`use of undeclared identifier 'legacy'`); post_stay compiles |
| c02 | `gen`: `#define LNS legacy::`, owned `int LNS q() {…}` | `legacy`, rebuilt body | **S1g** | same |
| c03 | `gen`: `#define DEFN(n) int legacy::n() {…}`, owned `DEFN(q)` | `legacy`, rebuilt body (name is an owned argument) | **S1g** | same |
| c04 | `gen`: `#define DEFQ(ns) int ns::q() {…}`, owned `DEFQ(legacy)` (the reverse) | `legacy`, **owned** file, tier 1 (argument) | not S1g. K2 on the `Redecl` row: `refuse(crossing)`, pin `q` | post_move rejected; post with the argument edited (`DEFQ(acme)`) compiles; post_stay compiles |
| c05 | c01's macro in `gen/m.h`, reached only by `-include gen/m.h` | `legacy`, rebuilt body | **S1g** | as c01 |
| c06a | `gen`: `#define INNER legacy`, `#define DEF_Q int INNER::q() {…}` | `legacy`, rebuilt body (of `INNER`) | **S1g** | as c01 |
| c06b | owned `#define WRAP DEF_Q`, `gen` has c01's `DEF_Q`, owned `WRAP` | `legacy`, rebuilt body | **S1g** | as c01 |
| c06c | `gen`: `#define GEN(x) x`, owned `GEN(int legacy::q() {…})` | `legacy`, owned file, tier 1 | K2: `refuse(crossing)` | post_move rejected; argument edited compiles |
| c07a | `gen`: `#define DEFP(a) int a##cy::q() {…}`, owned `DEFP(lega)` | pasted, made by a rebuilt definition | **S1g** | as c01 |
| c07b | the same macro in an owned header | pasted, made by an owned definition | K2: `refuse(crossing)` (no edit of a pasted token) | post_move rejected; post_stay (a pin) compiles |
| c07c | `gen`: `#define DECLP(n) int n##_x();` inside an owned `namespace legacy {` | the owned opening's `legacy`, tier 0 | **moves** | post_move compiles |
| c08 | `STR(legacy::q)` with `#define STR(x) #x` | none: no declaration, no written-ref row | nothing; the string keeps its bytes (not Slip's to change; no refusal) | both compile |
| c09 | `dep`: `#define DEF_Q int legacy::q() {…}`, owned `DEF_Q` | (P1 decides first) name `q` spelled read-only | **S1** | post_move rejected; post_stay compiles |
| c10 | `dep`: `#define LNS legacy::`, owned `int LNS q() {…}` | `legacy`, read-only body; name owned | K2: `refuse(not_owned)`, pin `q` | post_move rejected; post_stay (a pin) compiles |
| c10b | `dep`: `#define DEFN(n) int legacy::n() {…}`, owned `DEFN(q)` | `legacy`, read-only body; name owned argument | K2: `refuse(not_owned)` | same |
| c10c | `dep`: `#define DEFP(a) int a##cy::q() {…}`, owned `DEFP(lega)` | (P1 first) name `q` spelled read-only | **S1** | same |
| c11 | `gen`: `#define GEN_DECLS namespace legacy { int g(); }` and `#define LEGACY_NAME legacy`; owned `GEN_DECLS` and `namespace LEGACY_NAME { int h(); }` | opening name, rebuilt body | **S1g** for `g`, `h` (B-open); references requalified | post_move rejected (`use of undeclared identifier 'g'`); post_stay compiles |

Read-only twins of c05/c06: P1 where the name is in the read-only body (S1), else
row 3 (`not_owned`). Read-only twin of c11: the name of the unit decides P1 (a unit
whose name is in the read-only body is S1); a unit whose own name is owned inside a
read-only-spelled opening is the existing `macro_body` block refusal.

Change of behaviour to note for c11: today a rebuilt macro that spells a whole
opening is refused with `macro_body` (fails closed, and blocks). Under this rule it
is S1g, because the opening's name is rebuilt text. *(Corrected by design 254r2 §5,
WP-254 fix round 3:)* A macro that spells only the `namespace` keyword (also `inline
namespace`, or `namespace` with attributes), whichever file defines it, does not bind
anything: the binding token is the name. When the name is a plain token of an owned
file the opening is `Owned(Editable)`: it is renamed, or split, like any other owned
opening, and the keyword's macro is untouched. clang-19 accepts the renamed image
(`254r2-own-g/cxx/d05`, two shapes; review 254c proved ten). What a `{` or `}` that
comes from a macro means is the block renderer's question when it must split the
opening (a brace it cannot write around); it is not an ownership question and this
unit does not answer it.

c04 is the one place the binding rule and "any token rebuilt" differ. The binding
rule is right: regenerating `gen` would not change `DEFQ(legacy)`, so S1g ("held
until derived edits") would be a hold that nothing releases.

### 1.4 Shape in the code

- One function decides P2, used by every caller:
  `binding_spelling(ast, sm, pp, d) -> Binding { Editable | Rebuilt | Uneditable(kind) | None }`
  in `relocate/ownership.rs`, built on `FileCache::spelled_class(sm, pp, loc) ->
  (FileClass | Outside, tier)`.
- `in_rebuilt_from_opening` becomes `binding_spelling(d) == Rebuilt`. Its two
  `loc_class` calls (`ownership.rs:60` and `:68`) go.
- `FileCache::loc_class` / `loc_file` are renamed `expansion_class` /
  `expansion_file`. No function named after a bare "class of a location" remains, so
  each of the 46 call sites states which question it asks. The fix round lists each
  call site with P1 or P2 in the handback (a table, one line each); the reviewer
  checks the table. Sites that today ask P2 with the expansion reading are WA-A
  variants: at least `ownership.rs:60/68`; `blocks.rs` `check_rebuilt_root_h`'s
  choice of rebuilt roots must use the same `binding_spelling`.
- `Uneditable(kind)` is not consumed by WP-254 beyond the existing opening
  refusal. WP-249 (K2) consumes the same function for declarator rows. Until WP-249
  lands, an uneditable B-qual declaration (c04, c06c, c07b, c10, c10b) moves and its
  declarator is not rewritten, as every X row does today (SF2, pre-existing). That
  fails closed at verify: a qualified declarator-id must redeclare, so the post does
  not compile (all five `post_move` images are rejected by clang). It is a false
  rejection, not a false acceptance, and it is WP-249's contract (tests in §7.3).
- verify is untouched by §1. `c_linkage_in_rebuilt` (expansion file or name-token
  spelling file rebuilt) stays as is.
- Spec edits: migrate §2.2 bit 5 text ("set when a binding token of the declaration
  is spelled in a rebuilt file; binding tokens are …", which also settles the
  reviewer's N2: a friend in a TU-scope class in a rebuilt file has no binding
  token under `--from` unless it is qualified; the fix round confirms with the
  existing test and narrows the code to the spec), migrate §4.3 (S1g definition),
  §10 N3 (points at the binding rule), edits §2.1 (rebuilt root = opening whose
  name token is rebuilt-spelled).

## 2. Which Kiln record answers it

Checked on Kiln `origin/main` `0873055eb`.

| need | Kiln record | present |
|---|---|---|
| the opening's name token | `kiln_ast::decl_extents::NamespaceDef.name` (and `NamespaceHead.flags NOT_SPELLED`) | yes |
| the declarator's qualifier components | written-ref table: `WrittenRef{range, entity, qualifier: RefQualifier, role: Redecl/SpecTarget/Nns}`; `Ast::decl_qualifier`; `explicit_inst_qualifiers` | yes |
| where a non-made token is spelled, through any depth of body and argument | `SourceManager::spelling_loc` under the range contract of Kiln `spec/ast.md` §18.2.1 (WP-3866): "in a `#define` for a name from a macro body, in the argument for one from a macro argument", one file range, never `None` for a row | yes |
| body / argument / made | `PpRecord::origin(sm, loc)`: `Origin::{File, Body{exp,tok}, Arg{exp,arg,use_tok,from,index}, Made{exp,kind,from,body}, Imported, Unknown}` | yes |
| the definition that pasted a token | `Origin::Made{exp: Some(e), kind: MadeKind::Paste}` → `exp(e).def` → `def(d)`: `Definition{source: DefSource, hash}` | yes |
| "cannot be trusted" | `REF_INEXACT`, `range_fault`, `RecordFlags` gaps, `ExpFlags::REGROUPED` | yes |

So: **yes** for every token of a name and qualifier that is a token somebody wrote
(file, body, argument, nested to any depth), and **yes, as far as the rule needs**
for pasted tokens. The rule asks "which definition made this token", which Kiln
records. It deliberately does **not** ask "which files contributed the characters of
a pasted token" (operand attribution): Kiln has no single record for that, composing
`Made.body` + `param_uses` + `args` in Slip would be re-derivation, and no decision
above needs it (a pasted binding token is never edited; it is S1g if a rebuilt macro
pasted it and a refusal otherwise).

Fail-closed answers, all inside the rule already: `Outside` (unknown, inexact,
builtin, command line, imported) never moves and never becomes S1g; it is row 3.

If the fix round finds a declarator kind under `--from` with no `Redecl`/`SpecTarget`
row or no range for its from-chain component, that is a Kiln defect (report with the
repro); the declaration is `Uneditable(Outside)` meanwhile.

## 3. One derivation of `kept`

### 3.1 The rule, and who is who

The rule is verify §9.2: for a mapped namespace, its members are the entities keyed
directly under it that are owned or dependency only by inclusion; every member left
in the post must be a `kept` key that is fit (`direct`, `kept_via`, states
unfit/via/held; `run.rs kept_rejected`).

- **Verify is the oracle.** `Counting::kept_index_of` + `rule_use::fit` read the two
  images. Nothing in verify changes.
- **The fold and its extractors are the claimant** (`StaySetPart.kept`/`local_kept`).
- They are, and must stay, **two independent checks of one rule**. Sharing one
  enumeration between them would make verify agree with the fold's mistakes. They
  share definitions at three levels only, each already single: the key of a
  declaration (`Walk::key`, `unit_id_of`), the unit class (Kiln's
  `units`/`UnitClass`), and fitness (`rule_use::fit`, used by verify and by
  `slip declare`'s `cover()`).
- Every disagreement fails closed today, which is why SF-B is `not_verified` and
  not a WA: claimant exports too few → `direct` stale; exports a key that moved →
  `kept_via`; an unfit key → `cover()` maps it to its owner or `kept_rejected`.

Design 220r2 / verify §2.3 already says what the claimant may do: it writes one
`stayer` line per key and **decides nothing about a key**. Both SF-B and MF-C are
the rebuilt path breaking that sentence:

- `fold.rs` ~1851 `non_unit_in_rebuilt = ever_rebuilt_opening && !ever_unit`
  withholds a key because the claimant judged it "not a unit". `legacy::kau` (an
  IndirectField keyed directly under the namespace) is a member to verify. (SF-B
  gap 1.)
- `ownership.rs` has its own loop over `ast.decls.ids()` with `rebuilt_keepable`,
  a second enumerator of "the units of an opening". It visits class-scope
  declarations (hence it needed `fit`, and M13 shows nothing pins that), and it has
  no path for the anonymous-union object variable that `members.rs`
  (`anon_union_object_keys`) has. (SF-B gap 2, MF-C.)

### 3.2 The derivation

**One enumerator.** The units of an opening are enumerated by
`members.rs::collect_subtree_units`, for owned openings and for rebuilt openings
alike. `ownership.rs`'s loop and `rebuilt_keepable` are deleted; the rebuilt root
calls the same function over the opening and marks every key it returns (its `out`
and its `unnamed` keys) `rebuilt_opening`. Its one parameter that differs:
`using enum` shadows are written for a rebuilt root and omitted in an owned block
(`writes_shadows`, ledger row 73); that stays an explicit argument, named, with the
ledger row cited at the call.

**The fold decides nothing.** The `non_unit_in_rebuilt` / `ever_unit` gate is
removed from the kept export: the rebuilt path is the owned path (every key whose
text stays and that is not a dependency in every observer is exported; SF-I2's join
of a non-unit to its units is unchanged). What a non-unit key means is `cover()`'s
answer (Own / Owner / Unfit) and verify's, as for owned stayers.

**`fit` has one home.** With the opening enumerator, class-scope declarations are
never visited, so `{KB, KD}` is the kept list by construction. `keepable_unit_key`
is left with one caller (`unnamed_content_key`). Its `rule_use::fit` call is then
either pinned or dead: the fix round adds the linkage-spec content test of §7.2 and
re-runs mutant M13; if M13 still survives, the call is deleted (an unpinned line in
trusted base is the defect MF-C names), and fitness lives only in `cover()` and
verify.

**Per construct** (rebuilt root; same answer as an owned all-stayers block, which is
the differential test of §7.2; fixture `cxx/c12_kept_shapes_in_rebuilt_root`
compiles pre and post):

| construct | kept keys | why |
|---|---|---|
| `static union { int kau; };` | `legacy::kau` (IndirectField, keyed under the namespace) and the unnamed object variable; the union type is a non-unit that follows them | verify counts both as members ("left legacy::kau, left legacy::(unnamed)") |
| the same in `namespace { }` | the same two, as `local_kept` (`unit_id_of` → `local_unit_key`) | TU-local keys |
| anonymous struct with a declarator (`struct { int ksf; } kso;`) | `kso`; the type follows | ordinary variable |
| class-scope `using KB::b;` | none; kept = `{KB, KD}` | not keyed under a namespace; never enumerated |
| unnamed-namespace content (`using namespace ::other;`, `using ::other::o;`, `static_assert`, `asm`) | their content keys as `local_kept` (`unnamed_content_key`); the implicit using-directive of the unnamed namespace is Kiln's `UnitClass::OnDemand`, not exported | as owned |
| `using enum KE;` | its shadows, in a rebuilt root (argument above) | verify counts them there |
| explicit instantiation (`template struct KS<int>;`, `template int KS<int>::mt<int>();`) | the unit key of the instantiation where Kiln's unit class is Declared/Derived; a member instantiation is a non-unit that `cover()` maps to its owner | as owned |
| `extern "C" { int kc(); }` | as the owned enumerator gives; verify's `c_linkage_in_rebuilt` exception unchanged | pinned by the differential test |

The reviewer's N5 (the wp222 oracle calls `keepable_unit_key`) stands as a note: a
test oracle that shares the claimant's code is not independent; the tests of §7.2
assert exact kept lists written by hand and the verify verdict instead.

## 4. Durable cache key (SF-D)

**Decision: the content digest of the running `slip` executable**, read once at the
start of `slip migrate survey` (now of `slip migrate run`, WP-1022; `std::env::current_exe()` → bytes →
`slip_model::hash::content_digest`), recorded in `SurveyMeta` as `tool_digest=<hex>`
and compared in `can_reuse_round0` with the rest of the meta. A meta without the
field, or a binary that cannot be read (replaced or deleted while running), means no
reuse. `fact_epoch` stays as a required field and as documentation; `slip=` and
`kiln=` stay for the reader of the file.

Why not a build-time source hash:

- A FactBlob depends on Kiln, `slip_kiln`, `slip_digest` (keys), `slip_model`
  (encodings) and `slip_refactor` (extractors): nearly the whole binary. A hash of
  "the extractor sources" needs a hand-kept list of what the extractor is, which is
  the hand-bumped epoch again in another form (the bug class is "the key does not
  cover the extractor").
- A source hash misses what is not source: the toolchain, features, profile,
  dependency versions, the Kiln pin moving between builds.
- The binary digest needs no build script, is what `census.rs` already does
  (`slip_digest` in `execute`), and the workers are the same executable
  (`commands.rs:555` starts them from `current_exe`).

Cost: hashing the binary once per run (tens of MB, milliseconds). On the corpus:
each **new binary** re-maps round 0 of the LLVM survey once, the cost of a cold
survey, as the census already pays per binary. A release or a migration run uses one
binary across its rounds, so policy-only re-runs (the purpose of the reuse) keep
their reuse. What is lost is reuse across rebuilds during development when only the
fold changed; that is accepted (correct first), and there is **no override flag** in
the product. If that loop becomes the bottleneck, the refinement is a later unit and
a design question of its own.

## 5. N1: an owned header reached only through a read-only header

Not the WA-A class, and not "file class decided by context instead of the lists" in
the sense of a bug: verify §2.1's lies-in rule is per inclusion on purpose. The text
of the read-only header may name what it includes
(`cxx/c13_owned_header_only_through_readonly`: `dep/ro.h` includes `own/viaro.h` and
calls `legacy::d3()`; if `d3` moves the post is rejected inside `dep/ro.h`, and the
stay image compiles). S1 for `d3` is the safe answer.

The defect is on the kept side: the fold's `dep_in_every_observer` gate keeps `d3`
out of `kept`, while verify counts it as a member (dependency **only by inclusion**,
`owned.rs::only_by_inclusion`). That is the SF-B class: the claimant withholds a key
the oracle counts. Fix: the ownership fact carries one more bit, `by_inclusion`
(set from the same per-inclusion reading the extractor already makes for
`dependency`), and the fold exports S1 keys that are dependency only by inclusion in
every observer.

**Separate unit, after WP-254.** It reproduces with no rebuilt file, it fails closed
(`not_verified`), it adds a fact bit (so it rides the new cache key), and WP-254's
round must stay small enough to close. Its tests are in §7.4.

## 6. Bug classes and the probes that close them

| class | instances so far | closes when |
|---|---|---|
| **A. A macro location read through its expansion where the spelling decides (or the reverse).** | WA-A; c11 (opening by expansion file); reviewer's N3 | no unnamed "class of a location" function remains; the handback's call-site table (P1/P2 per site); probes: every row of §1.3 as a test, each also with the macro reached through `-include`, nested one level, and with read-only instead of rebuilt |
| **B. The units of an opening enumerated in more than one place.** | round 1 SF1; SF-B gap 2; MF-C | one enumerator; the differential test (same text, rebuilt root vs owned all-stayers block, same kept keys); probes: each construct of §3.2's table, at namespace scope, in a nested namespace, in an unnamed namespace, in a linkage spec |
| **C. The claimant decides about a key.** | N2 round 1 → `non_unit_in_rebuilt` (SF-B gap 1); `fit` in `keepable_unit_key` (M13); N1 (`dep_in_every_observer`) | no gate on unit-ness or fitness in the fold's kept export; exact kept lists asserted by hand; mutants M12, M13 and "re-add the gate" killed |
| **D. A cache key that does not cover what produced the cache.** | WA1; SF-D | `tool_digest`; probes: other digest, missing field, unreadable binary; audit line in the handback that no other store reuses FactBlobs (round 2 found only `can_reuse_round0`) |
| **E. A stay that follows from the lists found by refusal (or by verify) instead of decided at the fold.** | c11 today (`macro_body`); unlisted files before OWN-G2 | §1.2 rows 1–2 are facts; refusals only for row 3 |

Every fix item below names its class; the implementer runs the listed variants plus
its own and lists them in the handback (project rule of 2026-11-29).

## 7. Tests (permanent, non-`zz`; C++ of each checked with clang-19 in `254r-cxx/`)

### 7.1 Ownership (class A, E)

In `crates/slip_refactor/tests/own_g.rs` unless said; each asserts reasons, kept, and
(through the verify target) `verified` under `Unwired`, and where the row says S1g,
that `Wired` releases it.

- `own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g` (c01: round 2 WA-A
  repro verbatim; `legacy::q()` reasons `[S1gGenerated]`, `mv` moves, post compiles).
- `relocate_render.rs`: `own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g_render`
  (the rendered post: `api.h` split into `legacy { q }` / `acme { mv }`, `gen/m.h`
  byte-identical).
- `own_g_rebuilt_macro_qualifier_only_stays_s1g` (c02).
- `own_g_rebuilt_fnlike_qualifier_in_body_stays_s1g` (c03).
- `own_g_rebuilt_macro_through_forced_include_stays_s1g` (c05).
- `own_g_rebuilt_macro_nested_stays_s1g` (c06a and c06b, two fixtures).
- `own_g_rebuilt_paste_made_qualifier_stays_s1g` (c07a).
- `own_g_rebuilt_paste_made_name_in_owned_opening_moves` (c07c), next to the
  existing `own_g_rebuilt_fragment_in_owned_block_moves`.
- `own_g_stringised_name_is_no_declaration` (c08: no reason, no refusal, no edit).
- `own_g_rebuilt_macro_spelled_opening_is_rebuilt_root` (c11, both `GEN_DECLS` and
  `LEGACY_NAME`: `g`, `h` S1g; H-M check sees the root).
- `own_g_rebuilt_macro_keyword_only_opening_is_owned_binding` (name token owned,
  `namespace` from a rebuilt macro: the unit moves, no refusal, `gen` byte-identical,
  the post verifies; variants `inline namespace`, an attribute, the macro reached by
  `-include`, a read-only macro). *(Corrected by design 254r2 §5.)*
- `own_g_readonly_macro_spelled_qualified_definition_is_s1` (c09), and
  `own_g_readonly_paste_name_in_body_is_s1` (c10c).
- The existing `own_g_rebuilt_qualified_definition_at_tu_scope_stays_s1g`
  (`gen/q.inc`) keeps passing unchanged.

### 7.2 Kept (class B, C)

- `own_g_rebuilt_root_anonymous_union_verify` (relocate_render via the verify
  target; SF-B repro, both variants: `static union { int kau; };` and
  `namespace { union { int kau2; }; }`): `verified`; kept contains `legacy::kau` and
  the unnamed object (variant: both in `local_kept`).
- `own_g_rebuilt_root_unnamed_ns_content_units_local_kept`
  (`namespace { using namespace ::other; }`, `namespace { using ::other::o; }`,
  plus `static_assert` and a variable): exact `local_kept`, `verified`, declare
  succeeds (kills M12).
- `own_g_rebuilt_root_class_using_decl_not_kept`
  (`struct KB { int b; }; struct KD : KB { using KB::b; };`): kept == `{KB, KD}`
  exactly.
- `own_g_rebuilt_root_linkage_spec_content_exact_kept`
  (`extern "C" { int kc(); }` and a content unit inside it): exact kept, `verified`
  (the M13 tripwire of §3.2).
- `own_g_rebuilt_root_using_enum_and_explicit_instantiation_exact_kept`.
- `own_g_rebuilt_root_kept_equals_owned_all_stayers_kept` (differential: the text of
  `cxx/c12_kept_shapes_in_rebuilt_root/pre/gen/k.h` once as a rebuilt root, once as
  an owned opening whose units are all pinned; same kept and `local_kept` key sets
  except the `using enum` shadows, which the test names).
- Mutants the round must report killed: M12 (`local_file: None`), M13 (drop `fit`,
  or the line is gone), M15 new (re-add a unit-ness gate in the kept export), M16
  new (`binding_spelling` reads the expansion location).

### 7.3 Declarator refusals (WP-249 contract additions; not WP-254)

- `k2_redecl_qualifier_from_owned_argument_refuses_crossing` (c04, c06c).
- `k2_redecl_qualifier_pasted_by_owned_macro_refuses_crossing` (c07b).
- `k2_redecl_qualifier_in_readonly_macro_refuses_not_owned` (c10, c10b).
- Each: the refusal names the unit as the pin; with the pin the run verifies.

### 7.4 Store and N1

- `survey_store_reuse_rejects_other_tool_digest` (`crates/slip_cli` tests: survey;
  rewrite `tool_digest` in `survey.<plan>.meta`; the second run re-maps), plus
  `survey_store_reuse_rejects_missing_tool_digest`, and the existing same-binary
  reuse test still reuses. Unit test: `SurveyMeta` round-trips `tool_digest`.
- N1's unit: `kept_exports_dependency_only_by_inclusion`
  (`cxx/c13_owned_header_only_through_readonly`: `d3` S1, in kept, `verified`) and
  `owned_header_through_readonly_and_directly_moves` (the control: the same header
  also included from owned code, in an observer where it is owned).

## Fix round 2 contract

Kiln is mutable: a missing or wrong Kiln record found here is a Kiln request with
its repro, not a patch in Slip. No second reader: nothing in this round looks at
bytes to decide where a token is. Every item's repro is a permanent test. Order
matters (F1 before F2 because both touch `ownership.rs`).

- **F1 (class A, E): binding spelling.** `FileCache::spelled_class`,
  `binding_spelling`, `in_rebuilt_from_opening` replaced, `loc_class`/`loc_file`
  renamed to `expansion_class`/`expansion_file`, `check_rebuilt_root_h` on the same
  function; spec edits of §1.4. Handback: the call-site table. Tests: all of §7.1.
  Variants: each shape through `-include`, nested once, read-only twin.
- **F2 (class B): one enumerator.** Rebuilt roots through
  `members.rs::collect_subtree_units`; `rebuilt_keepable` and the ad hoc loop
  deleted; the `using enum` argument named. Tests: §7.2 differential, anonymous
  union (gap 2), unnamed-namespace content, class using-declaration.
- **F3 (class C): the fold decides nothing about a key.** Remove
  `non_unit_in_rebuilt`/`ever_unit` from the kept export; settle `fit` in
  `keepable_unit_key` (pinned or deleted, say which). Tests: anonymous union gap 1,
  linkage-spec exact kept; mutants M12, M13, M15, M16 reported.
- **F4 (class D): `tool_digest`.** §4. Tests: §7.4 store tests. Handback: the audit
  line (no other reuse of FactBlobs).
- **F5: spec and docs.** migrate §2.2 bit 5 (settles N2), §4.3, §10 N3; edits §2.1;
  `spec/harness.md:1364` usage line and the xtask path base (N4).
- **Not in this round:** K2 declarator refusals (WP-249, tests §7.3; schedule it
  next, since until it lands c04/c06c/c07b/c10/c10b are false rejections at
  verify); N1 (own unit, §5); the `spelled_in` Kiln request (below).
- **Stop rule.** If F1 needs a token Kiln gives no range or origin for, or F2 shows
  the two enumerators differ for a reason other than `using enum`, stop and report;
  do not patch around it.

## Kiln requests

**None blocking.** Records read, all on Kiln `origin/main`:
`NamespaceDef.name` / `NamespaceHead` (opening name); the written-ref table
(`Redecl`, `SpecTarget`, `Nns`, `RefQualifier`, `REF_INEXACT`, `range_fault`) with
its range contract (Kiln `spec/ast.md` §18.2.1); `Ast::decl_qualifier`,
`explicit_inst_qualifiers`; `SourceManager::spelling_loc`; `PpRecord::origin`,
`exp`, `def` (`Definition.source`, `.hash`); for kept, Kiln's unit classes
(`UnitClass`, the IMPLICIT flag) as today.

**KR-254r-1 (non-blocking, small; no design part).** One query for "where was this
token written", so that Slip has one reader of `Origin`:

```
PpRecord::spelled_in(&self, sm: &SourceManager, loc: Loc) -> SpelledIn
enum SpelledIn {
    File(Loc),            // a token of a file: tier 0
    Arg(Loc),             // a macro argument; the file location of its text
    Body(DefIx, Loc),     // a replacement-list token; its location in the #define
    Made(DefIx, MadeKind),// made by ## or # in that definition's replacement list
    Outside,              // builtin, predefined, command line, restored, imported, unknown
}
```

Semantics: total; `Arg` follows `Origin::Arg.from` to the end (an argument written
inside another macro's body answers `Body` of that macro); `Body`/`Made` only for a
`DefSource::File` or `ForcedInclude` definition, else `Outside`. Today three Slip
sites read `Origin` themselves (`survey_directives.rs:844` `tier_of`,
`survey_pp.rs:653`'s argument chain, and F1's `spelled_class`); that is class B
waiting to happen. Until it lands, F1's `spelled_class` is the one Slip function
and `tier_of` calls it; no workaround-ledger entry is needed because nothing is
emulated (it composes `spelling_loc` and `origin`, both Kiln records).

Not requested: per-operand attribution of pasted tokens (no decision needs it).
