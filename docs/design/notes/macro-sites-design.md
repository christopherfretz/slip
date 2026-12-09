# Macro sites in the migration: written places, landings, and the road from refused to proved (Fable, 2026-12-08)

Written 2026-12-08 21:37 EST. Slip `98df7bddc`, Kiln pin `8a9607c93`.

Read: `docs/design/04` whole; notes `195ka` (§4, §8, proofs `mb1`–`mb3`), `195k`, `180r2`; `spec/edits.md` §1, §2.2, §2.3, §4.2–§4.3, §5.3–§5.4, §6.2, §8; `spec/migrate.md` §11 (RQ rules, §11.3–§11.5, §11.8–§11.9); `spec/verify.md` §4.4, §8 (limits), §10; `spec/digest.md` §9 G-str (WP-188); `docs/design/03`; `requalify/{claims,rows,spell}.rs`; `slip_kiln/{ranges,sites}.rs`; KR4, KF3 §2.1, ledger row 49; Kiln `kiln_pp/src/record.rs`, `record/stage3.rs`, `spec/source.md` "Editable file ranges", `spec/ast.md` (requal reasons), `docs/BACKLOG.md` WP-3876; the gtest and YAMLTraits macros in the corpus; the four memory rules.

Ran: 6 clang++-19 proofs, `research/designs/fable-macro-sites-cxx/` (`sh run.sh` rewrites `RESULTS.txt`). Built nothing; ran no Slip or Kiln code. Every count below that is not from the brief is a prediction and is marked.

## 0. Decisions

1. **The 485 `crossing` sites are not a research problem. They are a switch that was never turned on.** `spec/edits.md` §2.2 has made tier 1 (a name written in a macro argument) editable since M2; Kiln's `editable_file_range` rule 4 gives the range through any depth of forwarding; reduce joins the derivations (§4.3, §5.3); verify §10.2 already says "a name in a macro argument that is substituted twice gives two references with one name range; each must have the key"; G-str (WP-188) already proves the stringized copy. Only the requalifier refuses: `rows.rs` `editable_span` returns `None` for any macro location, which makes the row class X, and `claims.rs` `x_arm` turns a tier-1 token that `Sites::name_token` *located* into `Reason::Crossing` by default. Package A1 removes that, with no new Kiln record.
2. **One model for all three shapes: a written place and its landings.** An edit is addressed to bytes where they are written (file text, argument text, a replacement list). Preprocessing copies those bytes to *landings*. The edit is right iff every landing that reaches the parser wants exactly that edit; landings that do not reach the parser (stringized, pasted, dropped) are a closed list with one rule each. Tier 1 and tier 2 differ only in how many landings there are and who enumerates them. This is Slip's existing site/derivation/observer model (§4.3, §5.3, §5.4); nothing new is invented in reduce.
3. **Verify is already sound for these edits, and stays the only thing that makes them safe.** It re-parses every observer that reads an edited file and compares every unit's digest, so every landing is compared where it lands. `wrong` is exposed in exactly one place, G-str, which is landed and bounded. The map-side rules below exist so that a plan the judge would reject is refused early, with pins, instead of ending the round "not verified". They are never what makes an edit safe.
4. **Stringizing: accept as a declared, reported change; this is the shipped mechanism (`strings_changed`, `--strict-strings`) and I recommend keeping it, with a per-macro allow-list for the production migration.** Refusing would block every `assert` and every gtest assertion, which is the migration. Framed for the owner in §3.
5. **Two new Kiln records, in this order: KM-1 `fates` (the forward record: what became of a written token; it is WP-3876, generalised from body tokens to argument tokens), KM-2 `written_range` (one Kiln answer for the range *and* the place of a span, body ranges included).** A1 needs neither. Tier 2 needs both.
6. **Macro bodies (tier 2) are edited at rung 3 only (rooted), by unanimity over every landing of every expansion in every observer, on KM-1.** A rooted spelling is the only one that means the same thing in every expansion context (proof `b2`); it is what LLVM's own macros already write. 195-Ka K8's rule "a stringized use refuses" is amended: a stringized landing follows the string policy when the same body token also has code landings (the xxhash `F` macro is exactly that: gtest stringizes its body tokens); a body token with *no* code landing in some expansion stays refused (`mb3`).
7. **The all-or-nothing policy does not change for macro sites.** A refused site means "this text must change and cannot"; leaving it produces an image P0 already said is wrong, which verify would reject. What changes is how few sites are refused and that every remaining refusal names its macro. §7.
8. **Named residue**, §8: `pasted`, mixed `crossing`, `not_a_file`, read-only bodies, `uses_disagree`, declarators inside invocations, whole-expansion names (`not_plain`), stringize-only observers, and uncovered argument text (an `assert` argument in an `NDEBUG`-only run is never seen, by anyone).

Sample arithmetic (4 units, 68 sites): A1 + V1 clear the 27 `crossing` sites (prediction: the name sites become edits or keeps; the A4 operator rows become class O, which takes no claim, as at tier 0). B1 clears the 40 `macro_body` sites of the TU-local `F`. The last site was not itemised in the brief; if it is C-shaped its argument half is A1 and its body half is B2.

## 1. The model

### 1.1 Places and landings

- A **written token** is a token Kiln lexed from a file. Its **place** is Kiln's `PpRecord::spelled_in`: `File` (tier 0), `Arg` (argument text of an invocation written in a file, tier 1), `Body(def)` (the replacement list of a `#define`, tier 2). A token inside `EXPECT_EQ(...)` that is itself written inside `#define F(...)` has place `Body(F)`: the place is where the bytes are, not what surrounds them after expansion. `Made` (`##`, `#`, builtins) and `Outside` (command line, predefines) have no bytes to edit.
- A **landing** is one thing preprocessing did with a written token. The closed list (KM-1's `Fate`): *delivered* to the parser at some location; *stringized* into a string token; *pasted* into another token; *dropped* (its parameter has no use, or its carrier was dropped); *invoked* (it became a macro's name, or punctuation of an invocation, on pre-expansion or rescan); consumed by a *directive*; *unrecorded* (a gap in the record).
- A **site** is the file range of a whole written name (R12: from its first component or `::` through its anchor), all of whose tokens have one place and are contiguous there. A name whose components have different places has no site (§8, `crossing`).

### 1.2 The lemma

Let `S` be the tokens of a site and `S'` a replacement made of identifiers and `::`, the anchor identifier unchanged. If no identifier of `S` or `S'` is a macro name where it is scanned, then preprocessing the edited text gives the token stream of the original with, at each landing of `S`:

| Landing | Effect of the edit |
|---|---|
| delivered | `S'` stands where `S` stood. The parser sees the same edit a tier-0 edit would make at that point of the stream |
| stringized | the string's text has the spelling of `S` replaced by the spelling of `S'`; nothing else in the string changes (proof `a2`: +1) |
| pasted, `S`'s first or last token is the joined edge | a different token is made (proof `a3` edge: ill-formed) |
| pasted, `S` interior to the argument | none of `S` is joined; its tokens pass through as delivered or stringized ones (proof `a3` interior) |
| dropped | nothing |
| invoked, directive | excluded by the premise; when it happens the premise failed |

and no other token changes. Argument collection is unaffected (`S'` has no comma or parenthesis); forwarding to a nested macro is the same statement applied again to the copy. The premise fails in two known ways: a component of `S'` is an object-like macro (the extractor's `to_ambiguous` guard and Kiln's `QualifierIsMacro` cover it), or a token of `S` is a function-like macro's name and one landing puts `(` after it on rescan (an *invoked* fate, seen only forward).

So: **editing a written name is equivalent to editing it at every delivered landing, plus a determined change of every string made from it.** It is sound to make when

- (U) every delivered landing wants the same replacement, byte for byte and key for key;
- (C) every delivered landing is accounted for: it is a row of this name at this site;
- (P) no landing is a pasted edge, invoked, directive or unrecorded;
- (S) stringized landings are admitted by the string policy (§3).

(U) is checked by Slip from Kiln's rows and P0. (C) and (P) are forward facts: KM-1. Until KM-1, A1 checks what the rows' own chains show (§5 A1) and verify is the judge of the rest.

Proof `a1` is why (U) is a rule and not a formality: `BOTH(v)` puts `v` in two scopes where it names two entities; any respelling of the one written token binds both; it compiles both ways and a value changes.

### 1.3 Argument text (Shape A, tier 1)

- Landings are confined to one invocation in one inclusion of one observer: the rows whose whole written name Kiln's `editable_file_range` maps to the site (rule 4, repeated through forwarding and through invocations nested in the argument).
- Each row is classed (§11.3) and proposed (P0) on its own, in its own lookup context. That is where "why it is respelled" is decided, per landing, by Kiln's recorded routes: nothing about macros enters P0.
- **Combining the landings of one site in one observer** (new §11.8 text):
  1. If any landing's row is class L, O, A or T: those classes are never edited. If every other landing is `keep`/`none`, the site is `keep`; if any other landing proposes an edit, the site is `refuse(uses_disagree)`. (A rooted spelling would switch off ADL for the class A landing; the mutant is caught by verify, but it is not proposed.)
  2. All landings class D or N with byte-identical outcome (same pieces, same key): that claim, `votes` = landings.
  3. Otherwise raise every landing to rung 3 (rooted: `::` and the whole path of the view holding *its* found declaration, RQ-17) and compare again. Identical: that `replace`. This is the ladder of 195-K §2.5 applied to several rows at once; it reads nothing new, and a `keep` landing accepts the rooted spelling exactly when its own found declaration's view spells the same bytes.
  4. Still different: `refuse(uses_disagree)` (new reason 51), pins the union of §11.9's pins over the landings.
- Class D at tier 1 (a declarator-id or specialization target written in an argument) needs Kiln's placement certificates, which answer `InsideMacroInvocation` today: `refuse(crossing)`, counted `m4.rq.t1.declarative` (§8).
- Across observers nothing changes: the site key is the file range, each observer and each inclusion is a derivation, and §5.4 gives live / `divergent` / `contested` / `site_refused`. An observer in which the argument is dropped makes no claim and its obligation is "not seen" there (§10.3): bytes only some observers compile need only those observers.

Argument used 0 times: no row, no claim, uncovered (`unsubstituted_arg`). Used 2+ times: the rule above. Stringized as well: §3. Stringized only: no row, so this observer proposes nothing; if another observer's edit lands on the bytes, verify is strict here (§8). Pasted: (P). Passed to a nested macro: rule 4 and the lemma, recursively; proof `a2` is the gtest chain.

### 1.4 Replacement lists (Shape B, tier 2)

The same statement with more landings: every expansion of that definition, in every observer, each possibly forwarded, stringized or dropped further.

- **Site**: the file range of consecutive body tokens of one definition (KM-2 gives it; Slip does not infer contiguity from entries). A definition is a `DefIx`: a macro redefined after `#undef` is two definitions and two sites; `push_macro`/`pop_macro` restore a `DefIx`, so they are one site. A body token that is a parameter is not a name: a name mixing body tokens and argument tokens is `crossing`.
- **Voters**: every delivered landing in every expansion, wherever the expansion is written, a read-only file included (a dependency expanding an owned macro still parses owned bytes; its rows vote and cannot be pinned, which is correct: it can only veto).
- **Outcome in one observer**: rule 1 of §1.3; then *always rung 3*. A relative spelling in a body is right in one expansion context and wrong in the next (proof `b2`: unrooted compiles and returns the wrong value; rooted is right everywhere). All landings `keep`: `keep`. All rung-3 proposals identical: `replace`, tiers bit 2, `votes` = landings, `MacroSite` = the `#define`'s own name token. Otherwise `refuse(uses_disagree)` (`mb2`).
- **(C) and (P) are mandatory here, from KM-1.** An argument's readings are bounded by one invocation; a body token's are open across the codebase, and WA-K2 (a body token read as a string or a class head in another expansion) is the recorded failure of doing this without a forward record. No tier-2 edit before KM-1 (ledger row 49's removal condition stands).
- **Across observers**: §5.4 as is. Two TUs that need two texts are `divergent`; one that keeps and one that replaces are `contested`; both pin the `replace`'s subjects (§11.8), which removes the edit next round. A definition no observer expands gets no claim: uncovered, reported (`unexpanded_macro`).
- Stringized landings: amended K8 rule. In an expansion where the token has at least one delivered landing that is a row of this name, a stringized landing is a string change under §3 (G-str proves it, package V2). In an expansion where it has none (`XSTR(NAME)`, `mb3`), `refuse(macro_body)`, cause `stringized_only`.
- Where the contested count on shared headers is not zero after B1, 195-Ka §3.4's `rung_floor` (K5) is the designed answer; its trigger is unchanged and B1 adds the counter (`m4.rq.t2.contested`).

**Namespace openings written in a body** (`LLVM_YAML_IS_SEQUENCE_VECTOR_IMPL`: `namespace llvm { namespace yaml {`) are the block planner's tier-2 arm, the same model with one extra condition: every expansion's opening is a whole rename (`AllMovers`, no stayer run). A stayer in any expansion would need a wrap written into the body, which every other expansion would also get: refuse `macro_body`, pins that expansion's stayers' blockers as today. This is 193-G2, package B2.

### 1.5 Shape C

`LLVM_YAML_STRONG_TYPEDEF(llvm::StringRef, MyString)` is not a third mechanism.

- Argument 0, `llvm::StringRef`, has six delivered landings, all type names (class N) with one found declaration: §1.3 rule 2, one `replace`, `votes` 6. That the landings are inside declarations the body makes does not matter: the holder of each row is a declaration Kiln parsed, its unit is keyed at the invocation (WP-221), and P0 reads its placement like any other.
- Argument 1, `MyString`, lands as declaring names (no rows) and as references to the class from inside it (class L). No claim; with KM-1 the declaring landings are *delivered, not a row of this name*, which matters only if some landing proposes an edit, and then it refuses (C). A written argument that names what the body *declares* is never respelled; a qualified one (`DEFINE(llvm::Foo::bar)`) is class D at tier 1 (§8).
- `LLVM_YAML_IS_FLOW_SEQUENCE_VECTOR(llvm::yaml::Hex64)`: the argument is §1.3 (four type-name landings); the body's `namespace llvm {` is §1.4's opening. The two are coupled through the ordinary run: if the opening is refused its pins keep `SequenceElementTraits` (and what it drags) in `llvm`, and the argument's P0 follows next round. No group is needed beyond the run being `indivisible`.
- An argument that is the *name of a namespace the body opens* (`DECLARE(llvm, Buf)` with `namespace ns { struct T; }`) is the block planner's tier-1 arm: the opening's name token has an argument site, every landing of it must be that opening's name or a qualifier row that agrees. Part of B2.

## 2. How this sits in the claim model (no new machinery)

| Existing piece | Use |
|---|---|
| `Claim.tiers` bit 1 / bit 2, `Claim.macro`, `votes` (§4.2, §4.3) | a tier-1 or tier-2 `replace`/`keep`/`refuse`; one claim per site per observer after §1.3's combination |
| §5.3 collapse, §5.4 outcome | cross-observer unanimity; `divergent`, `contested`, `site_refused` |
| §11.8 subjects on a `replace`, §8.3 join | a contested macro site pins the movers the name depends on |
| §11.9 pins | a refused macro site pins the union over its landings |
| Spelled pieces, verify §10 | one obligation per site, answered by every landing's reference |
| New: reason `uses_disagree` = 51 | landings of one written name need different text, in one observer |
| New: causes on `macro_body` / `crossing` refusals (notes, counters) | `stringized_only`, `use_unrecorded`, `invoked`, `directive_use`, `record_gap`, `declarative`, `va_opt` |

The requalifier's builder rule "two different `replace`s at one site fail the map" stays for tier 0 and becomes §1.3's combination for tiers 1 and 2.

## 3. Stringizing (a policy question for the owner)

**What it is.** `ASSERT_EQ(sys::fs::x, y)` uses its first argument twice: once as code, once as text (`#v1`) for the failure message. Respelling the name in the source necessarily changes that text: the message that said `sys::fs::x` says `::llvm::sys::fs::x`. `assert(x)` does the same in debug builds. The code does not change meaning; the *string the program holds* does.

**Severity.** It is an output change, not an internal one, but of a narrow kind: only text produced by `#`, only at sites Slip edited, and only the name's own characters. It matters to a program that reads its own stringized text at run time: a death test matching an assertion message, a registry keyed by `#name`, a serialisation tag. It cannot change which function is called or what type anything has. A string whose size or content is read at compile time is not covered by this allowance: verify compares that strictly and reports it (proof `a2`: the array bound changes; that is a mismatch, not a note).

**Options.**

| | Option | Cost |
|---|---|---|
| R | Refuse every edit inside an argument the macro also stringizes | Every gtest assertion and every `assert` whose argument needs a respelling is refused. That is 27 of the 68 sample sites and most of the 485; no test file and no asserting function converges. The migration does not happen |
| N | Accept; verify proves the string changed by exactly the respelled name and nothing else; every affected unit is listed (`strings_changed` note). `--strict-strings` turns notes into failures | Failure messages change. Code that matches stringized text at run time may behave differently, and Slip tells you where (per unit today; per macro after the follow-up below) |
| L | N, but strict by default, with an allow-list of macro names whose strings are declared diagnostic-only (`assert`, `EXPECT_*`, `ASSERT_*`, ...). A stringizing macro not on the list fails the run | One list, reviewed once, from the macro audit. A registration macro nobody thought about cannot slip through as a note |

**Recommendation.** N is what Slip does today (design 04 §2, WP-188) and is right for the LLVM curve. For the production migration I recommend L: it is the same proof, with the operator's explicit sign-off per macro instead of per run. L is a small follow-up (group the notes by macro definition, add the list to the policy file); it does not block anything below and moves no curve number, so it is not in the package plan. **Not blocking**: the plan proceeds under N unless the owner says R.

What no option covers: a name that appears *only* inside a stringized argument (`NAME_OF(llvm::T)`). No code names anything there, so there is nothing to prove; Slip never proposes an edit from it, and if another observer's edit lands on those bytes verify fails that observer (§8).

## 4. Verify

**What it compares.** Unchanged: for every observer that reads an edited file, the post-image is parsed by Kiln from scratch (expansion included) and every unit's digest is compared under the rules: each type, callee, chosen specialization, conversion and constant. A macro edit has no special path. Every delivered landing is inside some unit (the test body, the inline function, the struct the macro declared), so it is compared *where it lands*; the digest never needs to know the token was written elsewhere. A landing the map did not foresee (a declaring use, a use in a context nobody modelled) is still in a unit's digest, which is why (C) is a convergence rule and not a safety rule.

**How per-expansion facts are attributed to the written token.** Two places need it, both in the trusted base:

1. *Spelled obligations* (§10.2). An obligation `(file, lo, hi, key)` at a site is answered by every reference whose name range ends at `hi`. A name range is Kiln's file range of the name's tokens, today at tier 0 or 1. Tier 1 is done: N landings give N references with one range, each must have `key`. **Tier 2 (package V2):** the name range of a reference whose tokens are consecutive body tokens of one definition is KM-2's body range; every expansion's reference answers; one with another key, or an unresolved one, fails the obligation. An obligation nobody answers is `unseen` and fails the run, as now.
2. *G-str* (`digest.md` §9, verify §4.4). A string literal is relaxed only when: it decays (its bound and bytes are not read at compile time); Kiln's record says it is a `#` product reached through plain argument hops; its text aligns with the stringized tokens Kiln lists; each edited token's *spelling location* lies in one applied edit that is exactly one spelled obligation; and the claim holds in **both** parses of this observer (pre: a resolved reference with exactly that range and key `K`; post: the obligation held). Everything outside the marked run is compared byte for byte. **V1** pins that this holds for the gtest chains (the stringized tokens are forwarded copies, three levels deep). **V2** admits a marked token spelled in a replacement list when the edit is that body site.

**What bounds `wrong`.** G-str is the only relaxation; a relaxed literal contributes a marker carrying the key, so two images differ under it only by the text of a name that denotes `K` in both. Clang on the post-image (T2) stays in the harness. No package below adds a relaxation except V2's tier-2 form of the same rule.

**What verify will reject that the map proposed** (loud, never `wrong`; each has a permanent test): a declaring or invoked landing before A3; a stringize-only observer; a string read at compile time; a second definition with identical text left unedited (new redefinition diagnostic).

## 5. Kiln requests (exact, ordered)

**KM-1. `PpRecord::fates`: what became of a written token (WP-3876, widened). Needed by B1, A3, B2. File today.**

```rust
pub enum Fate {
    Delivered { at: Loc },            // the parser received it as the token at `at`
    Stringized { made: Loc },         // its spelling went into the string made at `made` (#, #__VA_OPT__)
    Pasted { made: Loc },             // `##` joined it with a neighbour into the token at `made`
    Dropped { exp: ExpIx, arg: u32 }, // substituted nowhere: no (active) use of that parameter, or its carrier was dropped
    Invoked { exp: ExpIx },           // it was the name, or `(` `,` `)`, of invocation `exp` on pre-expansion or rescan
    Directive { exp: Option<ExpIx> }, // a directive consumed it (a condition, an `#include` operand, `_Pragma` text)
    Unrecorded,                       // REGROUPED, a restored or imported definition, exhausted location space
}
/// `at`: the spelling location of a token written in a file: file text, argument text, or the
/// replacement list of a recorded `#define`. For a body token, `exp` is the expansion of its
/// definition the fate belongs to; for the others `None`.
pub fn fates(&self, sm: &SourceManager, at: Loc) -> impl Iterator<Item = (Option<ExpIx>, Fate)> + '_;
```

Invariants:
- F1 *Closed world.* Unless an `Unrecorded` is yielded, the list is every fate. Every location `l` the parser received with `spelled_in(l)` equal to `File(at)`, `Arg(at)` or `Body(_, at)` appears exactly once as `Delivered { at: l }`, and nothing else does.
- F2 *One token, one fate per copy.* A copy forwarded into a nested invocation is followed to its own fates; it is never reported as an intermediate state.
- F3 A paste whose other operand is a placemarker joins nothing: the token continues to its next fate. A token interior to a pasted argument is not `Pasted`.
- F4 A made token ends the walk. `fates_of_made(made: Loc)` answers the same question for a made token (was the string delivered, dropped, stringized again); Slip needs it only for reports.
- F5 For a body token, an expansion in which the token was not produced (`__VA_OPT__` not taken) yields `Dropped`; every expansion of the definition yields at least one fate; a definition never expanded yields none.
- F6 Order is preprocessing order; the same input gives the same list. Recording changes no token, diagnostic or `Loc`. Cost counted in `PpRecord::bytes`; built on first use is fine.

Acceptance cases (`-fkiln-dump-pp-record`, one line per fate):

| # | Source | Fates |
|---|---|---|
| 1 | `#define CHECK(c) ((c) ? 0 : fail(#c))` / `CHECK(L::ok(x))` | `L`: delivered, stringized |
| 2 | `#define TWICE(x) x + x` / `TWICE(L::v)` | `L`: delivered ×2 |
| 3 | the gtest chain of proof `a2` | first token of `v1`: delivered ×1 (through three plain hops), stringized ×1 (in `PRED2_`) |
| 4 | `#define EAT(x)` / `EAT(L::T)`; `assert`-shaped macro under `NDEBUG` | dropped |
| 5 | `#define INIT(ns) ns##_init()` / `INIT(L)`; `#define CAT(a,b) a##b` / `CAT(L, )` | pasted; delivered |
| 6 | `#define TAIL(x) k_##x` / `TAIL(a + L::v)` | `a`: pasted; `L`, `v`: delivered |
| 7 | `#define G(n) (n)` / `#define CALL(f) f(1) + f` / `CALL(G)` | `G`: invoked, delivered |
| 8 | `#define LOG(m) L::log(m)`, three expansions, one inside `#define W(x) x` / `W(LOG(1))` | body token `L`: delivered ×3, each with its expansion |
| 9 | `mb3`: `#define NAME ::L::f` / `XSTR(NAME)` and a plain `NAME()` | per expansion: stringized; delivered |
| 10 | `#define F(n) EXPECT_EQ(g(n), h(n))` over the chain of case 3 | body token `h`: per expansion, delivered and stringized |
| 11 | `#define V 1` / `#if V` | body token: directive |
| 12 | `#define V a` / `V` / `#undef V` / `#define V b` / `V` | each definition's token: one fate, its own expansion |
| 13 | `EXPECT_TRUE(LIKELY(L::x))` with a stringizing outer macro | `L`: stringized (outer, raw), delivered (through both) |
| 14 | an invocation flagged `REGROUPED` | unrecorded |

When it lands it also replaces `survey_pp.rs`'s own derivation of dropped arguments (the code behind WA5): that is fix-up infrastructure by today's rule.

**KM-2. `PpRecord::written_range`: the bytes and the place of a token span, in one answer. Needed by V2, B1; removes `not_plain` for whole-expansion names.**

```rust
pub enum Place { File, Arg { exp: ExpIx, arg: u32 }, Body { def: DefIx, toks: (u32, u32) } }
pub struct Written { pub file: FileId, pub lo: u32, pub hi: u32, pub place: Place }
pub enum NoWritten { Mixed, Made, NotAFile, Directive, Regrouped, Unknown }
pub fn written_range(&self, sm: &SourceManager, span: Span) -> Result<Written, NoWritten>;
```

- W1 `Ok` means: replacing bytes `[lo, hi)` of that file's text replaces exactly the tokens `span` stands for, at every landing of them, and no other token. `File`: `editable_file_range` rules 1–3 as now. `Arg`: rule 4, and **the argument's own bytes also when the span is the whole expansion** (`ID(foo)` gives `foo`, not `ID(foo)`: KF3 §2.1 item 2, asked before). `Body`: both ends in one replacement-list entry; the bytes are that part of the `#define`, inside its replacement list, holding no newline other than a splice.
- W2 `Mixed`: the tokens of the span are not all written in one place (`legacy::T` with `T` a parameter; `NS::f` with `#define NS a`). `Made`: a token of it is spelled in scratch space.
- W3 `Arg.exp` is the innermost invocation *written in that file* whose argument holds the bytes; `Body.toks` are body token indices of `def`, inclusive.
- W4 The place agrees with `spelled_in` of every token of the span.

It replaces Slip's derived tier (`ranges.rs` "What is Slip's"), the walk in `sites.rs`, and `ranges::spelled_range`. Acceptance: KR4 cases 1–6, 13, 14 with the place printed; `ID(foo)`; `#define M() a::b::c` (toks 0..4); a name split by a line splice inside a `#define`.

**KM-3 (later, census first). Placement certificates inside an invocation.** `respell_admissible`, `respell_namespace_declarator_admissible`, `respell_member_declarator_admissible` answer `InsideMacroInvocation` for a row written in argument text or a body. Asked: evaluate the boundary rules (`QualifierGlues`, `QualifierIsMacro`, `TriviaInExtent`) at the written site *and* at each delivered landing (the token before a landing comes from the body, not from the file). Needed only for class D names in macros; filed when `m4.rq.t1.declarative` says how many.

**Relied on, already there:** `editable_file_range` rule 4; `PpRecord::{origin, spelled_in, param_uses, args, exp, expansions_of, def, made, stringized_tokens, gaps}`; written-ref rows at macro locations. **Not needed:** KR-7 (b) and (c) (the exact-path judge for a replacement-list edit) stay filed for K3; the J0 loop does not call them.

## 6. Packages

Every brief says: Kiln is mutable (a missing record is a Kiln request, never a Slip patch); "a second reader" and "fix-up infrastructure" are finding classes; every review finding's reproduction lands as a permanent non-`zz` test. Tests named below are the minimum set.

| # | Package | Depends on | Clears (sample) |
|---|---|---|---|
| V1 | verify: G-str on forwarded arguments (trusted base) | none | makes A's units `verified`, not `changed` |
| A1 | requalify: tier-1 names | none (V1 for the end-to-end case) | 27 / 68 |
| K1, K2 | Kiln KM-1, KM-2; each followed by a pin move | none | — |
| V2 | trusted base: tier-2 name ranges, body edits | K2 pin | enables B1 |
| B1 | requalify: tier-2 names, local and shared definitions | V2, K1 pin, A1 | 40 / 68 |
| A3 | arguments: the complete account | K1 pin, A1 | none; turns verify rejections into pinned refusals |
| B2 | block planner: openings written by macros (193-G2) | B1 | the YAML body half (closure) |
| A4 | declarators and whole-expansion names in arguments | K2 pin; KM-3 | census decides |

**V1. G-str holds on the gtest chains.** Tests at the verify level with hand-written pre and post images, no requalifier. If any fails closed, the fix is in this package (independent review: trusted base).
- Done: `vr_gstr_gtest_eq_three_hops` (`EXPECT_EQ` → `EXPECT_PRED_FORMAT2` → `GTEST_PRED_FORMAT2_`, `#v1` on a forwarded copy), `vr_gstr_gtest_true_stringize_one_hop_in` (`EXPECT_TRUE` → `GTEST_EXPECT_TRUE`'s `#condition`), `vr_gstr_invocation_nested_in_arg` (`EXPECT_TRUE(LIKELY(L::x))`) are `verified` with one `strings_changed` note each; `vr_gstr_sized_literal_strict` (proof `a2`, `sizeof(#x)`), `vr_gstr_stringize_only_observer_changed` (proof `a4`), `vr_gstr_pasted_then_stringized_strict` are `mismatch changed`; the mutant "mark any literal that contains an edited token" is killed. CI cost head vs main reported.

**A1. Tier-1 names in the requalifier.** No Kiln change, no reduce/apply/verify change.
- `rows.rs`: `editable_span` returns the site with its tier; a whole written name with a `Tier::MacroArgument` range in an owned file, every component located by `Sites::name_token` at tier 1, is classed by role (O, A, T, D, N), not X. Class X keeps: inexact rows, no range, a component written in a body or made, a read-only file.
- Group the rows of a unit by claim site; combine by §1.3 rules 1–4. Class D at tier 1: `refuse(crossing)`, counted.
- What the rows' own chains show, read from Kiln and nothing inferred: for each row, each `Origin::Arg` hop to the file; at each hop `param_uses(def, arg)`. A `PasteOperand` use: `refuse(pasted)` (over-refuses the interior case of `a3` until A3; counted `m4.rq.t1.paste_hop`). A use `in_va_opt`, a `REGROUPED` expansion, `Origin::Unknown`, an incomplete record: `refuse(crossing)`, cause `record_gap`/`va_opt`. A `Stringized` use: the claim carries the note `stringized <macro>`; counted. No claim of completeness is made in A1: an argument copy that is not a row is the judge's (verify's) until A3, and the spec says so.
- `spell.rs`: the anchor may be a tier-1 `Located::At`; the trivia rule (gaps of exactly 2 bytes) is checked on the components' file ranges as now. `claims.rs`: tier bit 1 and `invocation_macro_site` on the claim; `x_arm` no longer defaults a located token to `Crossing`.
- Spec: `migrate.md` §11.3 (class X row), §11.4 (class X paragraph), §11.8 (landings of one site), §11.11 counters; `edits.md` §4.2 reason 51.
- Tests (`relocate_render`, each judged by clang 19 and `slip verify` where it produces an image):
  `rq_t1_gtest_eq_respelled` (A1, A2, A5 shapes), `rq_t1_expect_true_template_arg` (A3: `isa<vfs::P>(x)`), `rq_t1_operator_row_is_class_o` (A4: no claim, image verified), `rq_t1_header_site_two_observers_one_claim` (`LLVM_UNLIKELY(!isASCII(C))` shape), `rq_t1_assume_aligned_parenthesised_arg` (Endian.h shape), `rq_t1_arg_twice_same_meaning_votes_2`, `rq_t1_arg_twice_two_meanings_refuses` (proof `a1`; pins are the union) with `rq_t1_mutant_first_landing_wins_verify_rejects`, `rq_t1_arg_twice_unifies_at_rung_3`, `rq_t1_adl_landing_blocks_rooting`, `rq_t1_typedef_macro_six_type_landings` (Shape C argument), `rq_t1_stringized_only_makes_no_claim`, `rq_t1_paste_edge_refuses_pasted`, `rq_t1_paste_interior_refused_until_fates`, `rq_t1_forwarded_two_levels`, `rq_t1_invocation_nested_in_arg`, `rq_t1_whole_expansion_is_not_plain` (`ID(L::x)`), `rq_t1_macro_redefined_between_invocations` (`#undef` then another definition: two invocations, independent sites), `rq_t1_dropped_in_one_tu_edited_by_the_other` (`NDEBUG` in one), `rq_t1_two_tus_two_spellings_contested_pins`, `rq_t1_stringize_only_tu_fails_verify` (conditional definition; not verified, never `wrong`), `rq_t1_declaring_landing_verify_rejects` and `rq_t1_arg_invoked_on_rescan_verify_rejects` (both flip to refusals in A3), `rq_t1_va_args_forwarded` (`LLVM_DEBUG` shape), `rq_t1_va_opt_refuses`, `rq_t1_def_file_included_with_two_definitions`, `rq_t1_mixed_body_and_arg_name_stays_crossing` (`mb2`'s `MK`), `rq_t1_to_component_is_a_macro`.
- Done: all of the above; on the 4-unit sample the 27 sites are live, kept or claimless, `wrong` 0, the units `verified` with notes; on the closure, `crossing` falls from 485 to a residue broken down by cause (prediction: under 40, mostly `declarative`, `not_plain`, mixed). The run's next blocker is `macro_body` (197).

**K1, K2.** §5, sent to the Kiln team with the acceptance tables and the probe files (it cannot read Slip's paths: inline). Each is followed by a pin-move package (WP-233 template) that B1/V2/A3 `depends_on`.

**V2. Tier 2 in the trusted base.** `slip_kiln::ranges` takes range and place from KM-2 (`Tier::MacroBody` added; the derived tier and `spelled_range` deleted); the interim directive-line refusal does not apply to a KM-2 `Body` answer and applies to everything else as before. verify §10.2: a reference's name range may be a body range. G-str condition 5: an edited token spelled in a replacement list is matched to a markable edit at that body site; the pre claim requires every expansion's reference to have `K`. Apply needs no change (byte-exact replace inside a line); a test pins that a replacement holding a newline is refused in a `#define`.
- Done: `vr_oblig_t2_every_expansion_answers`, `vr_oblig_t2_one_expansion_other_key_fails`, `vr_oblig_t2_unexpanded_is_unseen`, `vr_gstr_t2_body_token_stringized_by_gtest` (the `F` shape), `vr_gstr_t2_xstr_only_strict` (`mb3`), `vr_t2_identical_redefinition_unedited_rejected`, `ranges_written_range_property` (every `Ok` satisfies W1 by re-preprocessing an edited copy); the existing tier-0/1 suites unchanged. Independent review; CI cost.

**B1. Tier-2 names.** §1.4. Rows grouped by KM-2 body site; `fates` of each component token gives every landing; (C): each `Delivered` is a row of this name at this site, else `refuse(macro_body)` cause `use_unrecorded`; (P): `Pasted`, `Invoked`, `Directive`, `Unrecorded` refuse with their cause; stringized by the amended rule; rung 3; unanimity; pins the union.
- Tests: `rq_t2_local_macro_40_expansions` (proof `b1`, the `F` shape, gtest inside the body: `votes` 40, notes), `rq_t2_two_definitions_after_undef_two_sites`, `rq_t2_push_pop_one_site`, `rq_t2_two_contexts_rooted_agrees` (proof `b2`) with `rq_t2_mutant_unrooted_verify_rejects`, `rq_t2_two_expansions_two_entities_refuses` (`mb2`), `rq_t2_stringized_only_refuses` (`mb3`), `rq_t2_pasted_use_refuses`, `rq_t2_used_in_if_refuses`, `rq_t2_declaring_use_refuses` (WA-K2's class head), `rq_t2_two_tus_disagree_contested_pins`, `rq_t2_never_expanded_is_uncovered`, `rq_t2_expanded_in_read_only_file_votes`, `rq_t2_conditional_definitions_per_tu` (`#ifdef A` picks the body: each definition its own site, only expanded ones vote), `rq_t2_body_token_is_parameter_crossing`, `rq_t2_macro_body_rooted_refusal_pins_found_only` (195-Ka's test, now the fallback path).
- Done: the tests; the sample's 40 sites are one live edit per name per definition; closure `macro_body` count and its residue by cause reported; `m4.rq.t2.contested` reported (K5's trigger).

**A3. Arguments: the complete account.** Replace A1's chain reading with `fates`: (C) and (P) as in B1; the interior-paste over-refusal goes; `rq_t1_declaring_landing_*` and `rq_t1_arg_invoked_on_rescan_*` flip to map refusals with pins; `survey_pp.rs` takes dropped arguments from `fates`. Counter `m4.rq.t1.stringize_only_runs` (owned argument text with only stringized fates): if a real run ever fails on it, the follow-up is a `keep` vote on those bytes, so reduce contests the other observer's edit and pins it.

**B2. Openings written by macros.** `plan_blocks`' tier-2 arm votes `replace` on the body token of a root opening when `fates` shows every landing is that opening's name and every expansion's opening is `AllMovers`; the tier-1 arm does the same for an opening named by an argument. Ledger row 49 closes: `k3_an_owned_macro_opening_refuses_macro_body_until_token_uses` flips; `wa_k2_one_expansion_two_copies_refuses` and `wa_k2_a_macro_body_token_read_otherwise_refuses` stay refusals, now by cause.

**A4.** `not_plain` whole-expansion names go with KM-2 (a one-line change once V2 lands; test `rq_t1_whole_expansion_respelled`); class D inside invocations waits for KM-3 and the census.

Order of work: V1 and A1 at once (one implementer, V1 first: it is small and A1's end-to-end test needs it); K1 and K2 to the Kiln team the same day; V2 when K2 is pinned; B1; then A3 and B2. Follow-ups outside the curve: the per-macro grouping of notes and refusals, and option L's allow-list.

## 7. One refused site still blocks the plan

Keep the rule. A `refuse` is not "Slip could not improve this"; it is "P0 says this text is wrong after the move and it cannot be written". A plan that skips it ships an image with a known-wrong name: verify rejects it, and if it did not, that would be `wrong`. There is no partial plan that is also a proved plan, for macro sites or any other.

What should change is around the rule:

- Far fewer refusals (A1, B1, B2), each with pins computed over *all* its landings.
- A refusal that ends `pin none` on a macro site is reported by macro definition with the landings that disagree or the fate that blocks, because the cure is then outside Slip's reach and is usually one hand edit: root the name in the body, split a two-meaning argument, or keep a unit. One macro accounts for many sites; the report should say "1 macro, 40 sites", not 40 lines.
- A read-only macro body that spells the old root (tier 2u) is a fold hold, not a requalifier refusal, as today; its cure is a stay or a compatibility declaration, which is the operator's policy and outside this design.

## 8. What stays refused, by name

| Name | Shape | Why |
|---|---|---|
| `pasted` | a component made by `##` or a builtin; a written name whose first or last token is a paste operand in some landing | the identifier the compiler resolved has no bytes, or the edit makes a different identifier. Fragment classes (04 R1) are later research |
| `crossing`, mixed | `#define MK(T) legacy::T`; `legacy::NS::f` with `#define NS a`; a macro that produces a qualifier | the name is not written in one place; the operator ruled QUAL-style macros stay refused |
| `crossing`, `declarative` | a declarator-id or specialization target inside an invocation | needs Kiln's placement certificates per landing (KM-3) |
| `not_plain` | `ID(legacy::x)`, the name is the whole expansion | Kiln's range is the invocation; goes with KM-2 |
| `uses_disagree` | one written name, landings needing different text (proof `a1`, `mb2`) | no single text is right; cure is a hand edit of the macro or its use |
| `macro_body` + cause | `stringized_only`, `use_unrecorded`, `invoked`, `directive_use`, `record_gap`; every body site before B1 | a landing that is not a proved name |
| `not_a_file` | a `-D` or predefined macro's body | no bytes in the tree |
| `not_owned` (fold `h_ro`) | a dependency's macro body spells the old root | cannot be edited; stay or compatibility declaration |
| `directive` | a name on an `#if` or `#include` line | not C++ lookup; a different transform (04 §4) |
| `contested` / `divergent` at a macro site | two observers want different text | existing rule; pins; K5 if the count warrants |
| (verify) `mismatch changed` | a stringize-only observer of edited bytes; a `#` string read at compile time | nothing names anything there, or the change is a real change of a constant |
| (not refused: uncovered) | argument text dropped in every observer (`assert` in an `NDEBUG`-only database, `LLVM_DEBUG`), a macro never expanded | nobody parsed it. Reported with `unsubstituted_arg` / `unexpanded_macro`; the cure is another configuration as observers (04 §5). **For a codebase with assertions this is the largest practical gap and it is not a macro-edit problem: run a debug configuration too** |

## 9. Unknowns and predictions

- Whether G-str passes the three gtest chains as landed is unverified here (read, not run). V1 exists to find out before A1's end-to-end case depends on it.
- The 485 → under 40 prediction rests on the sample's mix (27 of 27 A sites are expression or type names in gtest and `LLVM_*` arguments). The closure's `declarative` and `not_plain` counts are unknown; A1's counters measure them.
- The corpus build's configuration (assertions on or off) decides how much argument text is uncovered. Unknown here; the survey's `unsubstituted_arg` total answers it.
- Cross-observer `contested` on shared body sites after B1 is not predicted; K5 is designed for it.
- KM-1's cost in Kiln (an index from spelling to entries) is Kiln's to measure; KR4 phase 0 put the whole record near the size of the source manager's own tables.

## 10. Proofs (`fable-macro-sites-cxx/RESULTS.txt`)

```
a1 two meanings   as written : compiles, exit 0      a1 edited      : compiles, exit 1
a2 gtest shape    as written : compiles, exit 0      a2 edited      : compiles, exit 3   (+1 text, +2 array bound)
a3 paste edge     as written : compiles, exit 0      a3 edited      : ill-formed
a3 paste interior as written : compiles, exit 0      a3 edited      : compiles, exit 0
a4 stringize only as written : compiles, exit 0      a4 edited      : compiles, exit 1
b1 local body     naive      : ill-formed            b1 body edited : compiles, exit 0
b2 two contexts   unrooted   : compiles, exit 1      b2 rooted      : compiles, exit 0
```
