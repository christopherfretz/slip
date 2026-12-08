# `verified-by-outcome`: is the tier sound, and what must it require

2026-12-07. Design answer to kiln-cut-fable.md §Q5 item 1.
Read only: nothing was built or run. Every C++ example below is constructed,
not compiled, unless it is quoted from a landed spec. Counts come from
cause-split-72.md (run at 80fb838cd) and WP-332's frozen table; forecasts are
marked as such.

Sources and how they are cited:

- `digest.md`, `verify.md`, `digest-kinds.md`: Slip `spec/` at origin/main
  cb1ac8803 (line numbers of that revision).
- `WP-153`: Slip `spec/landed/digest/WP-153.md`, same revision.
- `subst.rs`, `attempt.rs`: Slip `crates/slip_digest/src/subst.rs` and
  `subst/attempt.rs` at `origin/wp/332-failed-substitution-attempts`
  (80fb838cd). Other Slip code at origin/main.
- `ast.md`: Kiln `spec/ast.md` at Kiln origin/main 62627168c. Slip pins Kiln
  f03c0ef95, which is older (see §7).

## 0. Verdict

**Adopt, with conditions, as a second tier that is reported separately and
never added into `verified`.**

- The tier is a claim about **behaviour**: every unit code generation reads
  compares equal and the same entities are emitted. `verified` stays what it
  is: behaviour **and** every name inside every substitution.
- The tier does not weaken anything verify claims beyond the translation
  unit. Substitution units do not protect other instantiations (§3). The
  proposal is not sunk on that ground.
- The conditions are stricter than the proposal's sentence. The waiver is
  for **Kiln-declared incompleteness of name records only**, on units
  present on both sides whose recorded evidence compares equal, and it needs
  two small changes in Slip's trusted base first, because today's shard
  cannot tell a waivable unit from one whose first cause hides a reader
  failure (§4, S1 and S2).
- **Stage 1 needs no new Kiln record.** Stage 2 (waiving one class of
  `kiln/spec-row-miss`) needs one: a frame class on `SpecMiss` (§4.5).
- The tier moves few files by itself: at most 6 of the 42 indeterminate
  files today (§5). Its value is that Kiln units 4, 5 and 7 leave the
  critical path, and those are the ones with no closed obligation set.
- It changes the project definition ("all types and function calls
  resolve exactly as before"). Types and calls of the program are still
  proved. Names inside substitution interiors that Kiln did not record are
  not. Adopted 2026-12-07; both numbers on every report.

## 1. What the substitution units guard: Slip's own specs already answer

The split the proposal argues for is already normative in Slip. It was made
when substitution units were designed.

- The standard for inclusion in a digest is code generation (`digest.md` §1
  principle 1, lines 19-24). Spelling is not meaning; a name that only a
  folded type or value holds is written in an operand unit, not in the
  program unit (`digest.md` §1 principle 2, §2.4 line 522 ff.).
- A failed specialisation is no unit. "What a failed candidate decides is
  recorded where it is decided": the callee an overload resolution chose,
  the declaration the address of an overload set resolved to, the partial
  specialisation an instantiation was made from, the value of a
  requires-expression or concept-id, the guide CTAD chose. "A candidate that
  fails before and after changes nothing; one that begins to succeed and
  wins changes the use's unit; one that begins to succeed and loses changes
  no meaning." (`digest.md` §2.1, lines 100-116.)
- "A failed substitution has no row. It contributes only its outcome, which
  is an operand of the unit that observed it." (`digest.md` §2.4 coverage
  item 3, line 844.)
- WP-153 §1 found the one case where "outcome equal, binding moved" changes
  behaviour (forced instantiation, §2.2 below) and §2 ruled: "Behaviour is
  WP-155's, first, and independent of everything below. This package is
  about names." WP-153 §3.10 first ruled failed substitutions out of scope
  entirely: "What its names bound before it failed is a limit of names,
  stated. What that binding instantiated is behaviour and is WP-155's."
  WP-332 later added failed attempts as name evidence.

So `verified` before WP-153 was the behaviour claim plus WP-155's emitted
rule. Substitution units (key kind 34) were added to extend the claim from
"same program" to "every name resolves as it did". The tier is the earlier
claim plus every substitution name Kiln did record. It is not a new, weaker
kind of proof. It is the proof Slip had, with the name evidence kept where
it exists.

## 2. Soundness within one translation unit

### 2.1 The claim, and what it rests on

Let P and Q be the pre-image and post-image digests of one observer. Call a
unit a **program unit** if its key kind is not 34 (`substitution`). Operand
units (kind 35) count as program units here: the tier does not waive them
in stage 1.

**Claim T.** If (a) every program unit compares equal under `verify.md` §4
with no `indeterminate` and no `derived_indeterminate` among them, and (b)
no derived unit carrying the emitted mark (flag bit 1) is on one side only,
then the code generated for the observer is the same under the mapping.

Why it holds, by the specs:

1. Code generation reads the AST nodes the program-unit streams write
   (`digest.md` §1 principle 1). Unknown means different (principle 6): a
   node Slip cannot write is `indeterminate`, which (a) excludes.
2. Every instantiation has a unit (`digest.md` §2.2, lines 224-268). If one
   is not held, `digest.instantiated.unheld` is non-zero and `<order>` is
   indeterminate with `digest/instantiation-unheld`, which (a) excludes. So
   an instantiation that an equal program unit refers to exists as a unit on
   both sides and is compared (`verify.md` §4 step 3).
3. An instantiation on one side only, referred to by nothing compared, is
   no finding unless it is emitted (`verify.md` §4 step 3, lines 2034-2063,
   rationale lines 2196-2330). (b) excludes the emitted case.
4. Every outcome of a substitution reaches the program through a consumer
   that is a program unit (table in §2.3). No outcome is consumed only by a
   substitution unit.

Claim T never mentions a substitution unit. What kind-34 units add on top is
names: lookups made inside substitutions whose results are not AST nodes of
the program. That is exactly `digest.md` §2.4's "written nowhere" class.

### 2.2 The one behaviour channel that is not an outcome

A lookup inside a discarded or unevaluated substitution can force an
instantiation that is emitted. Quoted from WP-153 §1:

```cpp
extern "C" int puts(const char *);
inline int note() { puts("registered"); return 1; }
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = note();
struct Base { static int s(); };
namespace n {
struct S : Base {
  template <class U = int> static auto s() { return (void)&Reg<U>::r, 1; }
};
}
template <class T, int = sizeof(T::s())> int call() { return 0; }
int main() { return call<n::S>(); }
```

If `T::s` moves between `Base::s` and `n::S::s`, `call<n::S>` is the same
specialisation, `main` is the same, and `Reg<int>::r` (with its dynamic
initialiser) appears or disappears. WP-153 §1 gives the same shape for a
substitution that later fails (`sizeof(T::s(), T::nope())`), a failed
partial match, and a candidate that is no longer considered. Its table says
the failing and no-longer-considered forms are closed by WP-155 only.

So the emitted rule is not an optional extra of the tier. It is the half of
the soundness argument that the outcome consumers cannot give. It is rule
R1 below and is not waivable.

### 2.3 Per substitution kind

"Recorded verdict" means: is success or failure of the attempt itself in a
compared record. Kiln key kinds are from `ast.md` §18.14.1 (line 11176 ff.).

| Substitution | Its outcome is consumed by (program unit) | Verdict of the attempt recorded? | Changed lookup, outcome equal: effect in this TU |
|---|---|---|---|
| Deduction that fails under SFINAE (kind 5, `Failed`/`Rejected`) | The selected callee of the call (`expr_core.rs` `call()`, ~400-440, writes the callee and arguments only); address-of-overload target; CTAD guide | Only if Kiln commits an attempt key: concrete arguments and at least one reached lookup, delegation or miss (`ast.md` §18.14.12, lines 12394-12395). Success commits no key (§18.14.3). | None, except forced emission (R1) |
| Deduction that succeeds, candidate loses | Nothing (it lost). The specialisation it formed is a derived unit whether or not it wins (WP-153 §3.11) and is no finding on one side only | No key | None (`digest.md` §2.1 line 111) |
| Partial specialisation match that fails (kind 1) | `SpecInfo.from` and `from_args`, written in the instantiation's `definition` unit (`digest-kinds.md` `SpecInfo`, line 5431 ff.; `digest.md` §8) | As above; non-dependent selection has no key at all today (WP-4774, cause `substitution/unkeyed`) | None, except forced emission |
| Alias template substitution (kind 4) | The canonical type, in every unit that holds the type; the key's root holds the built nodes (`ast.md` §18.14.10) | Completed: key with outcome | None: the type is the outcome |
| Default template argument (kind 3) | The identity of the specialisation (its arguments are in the canonical key) | Completed: key; failed: empty root | None |
| Default function argument | The `default_argument` unit of the specialisation, compared where used | n/a (an instantiation, not a discarded substitution) | n/a |
| Satisfaction, requires (kind 2; C++20) | The stored result of `ConceptSpecializationExpr` / `RequiresExpr` (`digest-kinds.md` lines 4149-4175, `.aux` result), the selected callee, the selected partial | Key with outcome `Unsatisfied`; repeats are marked diverged, not re-recorded | None, except forced emission. Not in the C++17 corpus. |
| `noexcept(expr)` | The resolved `exception_spec` unit, resolved on both sides wherever it is observed (`verify.md` rationale, lines ~2228-2240); `CXXNoexceptExpr.b` stored result | n/a | None |
| `explicit(bool)` (C++20) | The selected constructor (`CXXConstructExpr` writes the constructor) | `SubstFailedKind` 2, no unit | None. Not in the corpus. |
| `decltype`/`sizeof` in a return type or NTTP type (kinds 5, 6) | The specialisation's type, or the candidate dropping out (then the callee) | As for deduction | None, except forced emission; the names inside are operand-unit names |
| Type traits | `TypeTraitExpr.b` stored result | n/a | None |

The specific attacks the question names:

**Failure turns into success, a candidate is added, selection unchanged.**

```cpp
namespace lib { struct X {}; }
template <class T> auto f(T t, int)  -> decltype(probe(t), void()); // 1: SFINAE
template <class T> void f(T, long);                                // 2
void g(lib::X x) { f(x, 0L); }
```

Pre: `probe(t)` finds nothing, candidate 1 fails, 2 is called. Post (a plan
that makes `probe` visible by ADL): 1 is viable, needs `long` to `int`, 2 is
still called. The call unit is equal, and the meaning of this TU is the
same; `digest.md` §2.1 says so in terms. A TU that calls `f(x, 0)` changes,
and its own call unit changes with it.

This flip is still **seen** in stage 1 of the tier. Pre has a `Failed`
attempt key for `f<lib::X>` (it reached the lookup of `probe`); post has
none, because success commits no key. A kind-34 attempt unit on one side
only is `derived_changed`, or `derived_indeterminate` when the unit is
indeterminate (`verify.md` §4 step 3 and its rationale "Indeterminacy takes
precedence"). Both fail the tier (R1, R4). The flip is invisible only when
Kiln commits no key for the attempt, and then Kiln owes a `SpecMiss`
(`ast.md` §18.14.12: every reached occurrence of a discarded attempt has a
covering keyed row or a `SpecMiss`), which is `kiln/spec-row-miss` on an
operand unit and blocks stage 1.

**An instantiation not performed in this TU.** Not this tier's subject: see
§3. No substitution unit exists for it either.

**Candidate sets.** Not recorded. A resolved call writes the selected callee
only (`expr_core.rs` `call()`). Found sets exist only for unresolved calls
in patterns (`digest.md` §8). This is the same in `verified`; the tier
changes nothing here.

**Verdicts.** Recorded and compared for every attempt that has a key (the
stream head writes the outcome, `subst.rs:596`; one-sided keys are
findings). Not recorded for an attempt with no key. Hence the rule in §4:
the tier's `wrong` guarantee rests on Claim T, and equality of the recorded
substitution evidence is required in addition, not instead.

**Diverged keys** (`substitution/diverged`). Kiln records the first run of a
key; a repeat whose evidence differs sets `subst_diverged` (`ast.md`
§18.14.1 lines 11241-11242: "Equal canonical arguments do not guarantee the
same substitution run"; §18.14.12 lines 12482-12486). Each run's outcome is
consumed at its own point of use, and that use is a program unit. Slip
already states the limit "a key's root is that of the first run"
(`digest.md` §2.3, line 470). What a diverged mark withholds is the names of
the later runs. Behaviour: covered by Claim T.

**Point of instantiation and friend injection.** A discarded substitution
that completes a class can inject a friend or move a point of instantiation.
Either matters only through a later lookup, and a later lookup that the
program uses is in a program unit on both sides.

### 2.4 What the tier does not prove (residuals, stated)

1. **Names in unrecorded lookups.** A lookup inside a substitution that Kiln
   counts in an account, withholds behind a diverged mark, or never keyed
   may bind differently. No rule of the tier sees it unless it changes a
   program unit or an emitted entity. This is the whole difference between
   the tiers.
2. **Diagnostics only clang issues.** If an unrecorded lookup moves, the new
   binding forces an instantiation, and that instantiation makes clang
   reject where Kiln accepts, the tier accepts a file clang rejects.
   Constructed example (not compiled):

   ```cpp
   template <class T> struct Box { T v; };
   struct P {};
   char size_probe(...);
   namespace m { template <class T> int size_probe(T*, int = sizeof(Box<T>)); }
   template <class T,
             class = decltype(size_probe((T*)0), typename T::nope())>
   void f(T*);                       // fails at T::nope before and after
   void f(...);
   void g() { f((P*)0); }
   template <> struct Box<P> {};     // error in clang if Box<P> was completed above
   ```

   If a plan error makes `size_probe` bind to `m::size_probe`, `Box<P>` is
   completed inside the discarded attempt and the later explicit
   specialisation is an error. In this example the lookup of `size_probe`
   is reached and recorded, so R4 catches it in both tiers; the residual
   needs the moved lookup to be one Kiln did **not** record, and needs Kiln
   not to issue the diagnostic. It is the existing limit "One front end"
   (`verify.md` §8, line 4105), widened by the unrecorded lookups. The clang
   judge of `corpus migrate` backstops it on the corpus; a production run
   without a judge does not have that backstop. `[[deprecated]]` under
   `-Werror` is the same class.
3. **Defence in depth.** In `verified`, a name that moves inside a
   substitution is caught even when Kiln's and clang's instantiation models
   differ. The tier relies on the emitted mark and on the limit "What is
   instantiated depends on the compiler modelled" (`verify.md` §8, line
   4108) for those names.
4. Limits both tiers share and the tier does not touch: only analysed
   observers (`verify.md` §8, line 3977), specialisations made only outside
   the run (lines 4086-4087), the trust boundary of row records
   (`digest.md` §2.4, line 877).

## 3. Beyond the translation unit

**What verify claims today.** The claim is per observer (`verify.md` §1,
lines 16-29, "It is checked per observer"; `digest.md` §1 principle 8).
`verify.md` §8 states that a template nothing instantiates is not verified
(line 3977 ff.) and that "Specialisations made only outside the run remain
outside verification" (lines 4086-4087). For out-of-corpus clients and for
dependencies that keep the old root, what stands between a migrated header
and a changed meaning is:

- the **declared (pattern) units** of the header's templates, compared in
  every in-run observer that includes the header;
- the **G-pat rules** of step 2r, which refuse a relaxed pattern pair unless
  its unresolved names are admitted (`verify.md` §4 step 2r and the
  `pattern_accepted` limits in §8).

**What a substitution unit holds.** One (template, arguments) substitution
that **this observer** performed. For other arguments it holds nothing. For
the same arguments in another in-run observer, that observer has its own
units and its own verdict.

```cpp
// migrated header
namespace root { template <class T> void use(T t) { helper(t); } }
// out-of-corpus client, never analysed
namespace old_root { struct X {}; void helper(X); }
void c(old_root::X x) { root::use(x); }
```

The binding of `helper` for `T = old_root::X` is made in the client. No
unit of any corpus observer records it, in either tier, unless a corpus
observer instantiates `use<old_root::X>` itself, and then that observer's
instantiation unit (a program unit) holds the selected callee.

**So: substitution units do not protect other instantiations.** They are not
a model of the template; they are a log of this observer's substitutions.
The tier leaves the pattern units and G-pat untouched. It weakens no claim
verify makes beyond the TU.

One honest loss: a recorded row is also a sample. If a lookup inside a
header template moved for the arguments this observer used, it probably
moves for a client's arguments too. The tier keeps every recorded sample
(R4). It gives up only the samples Kiln did not record, which `verified`
does not have either: it has an indeterminate file instead.

The flagged plan defect in cause-split-72.md (the plan moves
`json::Object`/`Array` `operator!=`, out-of-corpus clients lose it) is of
this out-of-run kind. Neither tier sees it. It is a planning rule, not a
verify rule, and is unchanged by this design.

## 4. Conditions, as checkable rules

An observer is **`verified-by-outcome`** when it is not `verified` and all
of R1 to R5 hold. Any failure leaves it exactly where §4 of `verify.md`
puts it today.

### 4.1 Rules over existing records

**R1. Findings.** The observer's findings are all `derived_indeterminate`.
No `indeterminate`, `changed`, `added`, `removed`, `derived_changed`,
`derived_only_pre`, `derived_only_post`. Step 2r is unchanged. (The last
two are WP-155 and are the behaviour guard of §2.2.)

**R2. Kind.** Every `derived_indeterminate` key has key kind 34
(`substitution`). Operand units (kind 35), instantiations, `<order>` and
every declared unit must be determinate and equal.

**R3. Causes.** In each image, for each such key, **every** cause raised on
the unit is in the waivable set W1:

| Cause | Kiln record it reads | Source |
|---|---|---|
| `substitution/unaccounted` | `SubstKey::unaccounted()` is `Some(n)`, n > 0, on the key or on a key it delegates to | `subst.rs:566`, `:646`, `:731-752`; `ast.md` §18.14.11 |
| `substitution/outcome`, incomplete-account form only | same, on an attempt | `subst.rs:577-578` |
| `substitution/diverged` | `subst_diverged` on the key or a delegated key | `subst.rs:576`, `:636`, `:743` |
| `substitution/delegation-unlinked` | an edge with no key link that is not trivial | `subst.rs:716` |
| `substitution/unkeyed` | `SpecRef::was_unkeyed` (sentinel unit) | `subst.rs:349` |
| `substitution/row-miss` | a `SpecMiss` naming the key's template | `subst.rs:296`, `:582` |

Not waivable, ever: `substitution/off`, `prefix-keys`, `module-keys`,
`incomplete`, `kind`, `local`, root and parameter causes, `head-operand`,
`row-unresolved`, `row-namespace`, `failure`, `attempt-entry`, an outcome
the kind does not allow, an account of `None` (`SUBST_NO_ACCOUNT`: no region
table, e.g. a keys-off prefix or a module image, `ast.md` lines
12044-12050), a collision, any inherited key or discriminator cause, any
cause an absorbed operand raised.

The principle: **waive what Kiln declares it did not record; never waive
what Slip could not read.** `ast.md` §18.14.11 line 12003 makes the W1
causes safe to rely on in this direction: "Over-reporting is acceptable;
under-reporting is a defect."

**R4. Recorded evidence equal.** For each waived key k, the multiset of unit
digests P(k) equals Q(k). An indeterminate unit's digest is still computed
and recorded (`digest.md` §10, line 3037), and `indeterminate()` writes no
bytes (`stream.rs:453-463`), so the digest covers everything Slip wrote:
kind, outcome, deduced arguments, slots, rows, edges, and for an attempt the
failure reason, entry, delegations and each row's lookup (`subst.rs`
562-650; `attempt.rs`). A key on one side only, or with differing digests,
fails R4. This is where "units whose recorded rows, roots and edges compare
equal" becomes a rule, and it is also what compares the verdict of every
keyed attempt.

**R5. Completeness preconditions**, on both shards:
`digest.instantiated.unheld == 0` (`digest.md` §2.2, §12 line 3677),
`digest.operands.names.unclaimed == 0`, substitution keys on and the table
whole (no sentinel other than `unkeyed`). R1 already implies the first; it
is stated so that a later change to `<order>` cannot remove it silently.

**R6. Reporting.** Run level, not per observer.

- `verified` and `verified-by-outcome` are separate counts everywhere:
  the verify report, `corpus migrate`'s classifier (a new outcome next to
  the seven of WP-272), the history line, and every curve the operator
  sees. They are never summed under the word "verified".
- `wrong` is counted over both: verify accepts in either tier and clang
  rejects or the meaning changes. It stays 0. A `wrong` in the tier only is
  reported as such and suspends the tier.
- Per observer in the tier, the report lists: waived units by cause and
  Kiln key kind, the sum of the keys' own accounts, the number of diverged
  keys, and the templates with the most waived units. This is the census
  the Kiln side needs anyway (unit 3).

### 4.2 Two changes Slip needs first (trusted base)

The rules cannot be evaluated on today's shards.

**S1. The kept cause must not hide a non-waivable one.** `Stream::
indeterminate` keeps only the first cause (`stream.rs:453-463`), and a
finding reports "the unit's first mark" (`verify.md` line 3577). In
`subst.rs` `stream()` an attempt raises `diverged` or `outcome` at lines
576-578, before the head, the rows, the edges and the attempt section are
walked; `head-operand`, row causes, `failure` and `attempt-entry` come later
and are dropped. A unit reported as `substitution/outcome` can therefore
also be a unit Slip failed to read. Rule: **a W1 cause is kept only if no
other cause is raised on the unit; a non-W1 cause replaces a kept W1
cause.** It changes no digest (causes write no bytes) and no scheme. It does
change which cause some reports show, once.

**S2. Split `substitution/outcome`.** Line 577 raises it for two different
facts: `evidence.unaccounted` (Kiln-declared, waivable) and
`!key.outcome.allows(key.kind)` (a record Slip does not understand, not
waivable). The incomplete-account form becomes `substitution/unaccounted`,
as non-attempts already use (line 646); `substitution/outcome` keeps the
disallowed-outcome meaning only. `account == None` gets its own
non-waivable cause. This also ends "one cause under two names"
(kiln-cut-fable.md Q1).

**S3.** The tier is computed after §4's comparison, from findings and
shards, in the code that implements §4. No new digest pass.

**S4.** Spec: `verify.md` §1 (the second claim, in the words of §2.1 and
§2.4 here), §4 (a step 5 with R1-R5), §8 (the residuals of §2.4 as named
limits); `digest.md` §2.5 (S1, S2). Harness: R6.

**S5. Tests, before the tier is counted on the curve.**

- Each rule fails closed, one fixture each: a unit whose first cause is W1
  and a later cause is not (S1); an attempt key on one side only; a
  recorded row that differs under an unaccounted key; a one-sided emitted
  unit under an otherwise clean tier candidate (the WP-153 §1 program and
  its failing variant); `unheld != 0`; account `None`.
- **Masking audit.** Run every existing `bad/` verify fixture with kind-34
  units ignored entirely. Each wrong image that then passes must be shown
  to be names-only: clang compiles both images and the generated code is
  the same under the mapping. One that changes behaviour means a fact is
  missing from a program unit; that is fixed in the program unit, and the
  tier waits for it. This audit is the empirical test of Claim T on
  everything Slip has already found, and it is the acceptance gate.

### 4.3 Which kinds qualify

All six Kiln key kinds qualify, attempts and completed keys alike; the rule
is on causes, not on kinds. The argument of §2 does not depend on the kind:
every kind's outcome has a program-unit consumer (§2.3). Restricting kinds
would add a rule with no soundness gain.

### 4.4 Kiln records needed for stage 1

**None.** R3 reads `SubstKey::unaccounted()`, `subst_diverged`,
`subst_delegations` with their key links and trivial marks, `spec_misses()`
and `SpecRef::was_unkeyed`. Slip reads all of them today.

### 4.5 Stage 2: one class of `kiln/spec-row-miss` (needs one Kiln record)

Every `SpecMiss` makes an operand unit, or `<order>`'s, indeterminate with
`kiln/spec-row-miss` (`operands.rs:141-148`, `operands/ledger.rs`;
`digest.md` §2.4 coverage item 2). That is kind 35 and stage 1 does not
waive it. Since the same miss raises `substitution/row-miss` on the key
(`subst.rs:296`), a file with `substitution/row-miss` always has
`kiln/spec-row-miss` too.

A miss can come from two different places:

- **(a) a frame that forms no specialisation**: a discarded attempt that
  committed no key, a repeat of a committed key, a key-less matching or
  satisfaction frame. This is the proposal's own domain: the frame's only
  product is an outcome, and Claim T covers it.
- **(b) a real instantiation** whose row could not be placed. On paper this
  is names only too (the instantiated body's bindings are in its
  `definition` unit). But Kiln tells clients that rely on "no row, so never
  substituted" to consult `spec_misses()`, and Slip has such clients: G-pat
  and `relax.rs` on the verify side, and the `slip_refactor` relocate and
  rename readers of `specs()` on the planning side. They were not audited
  for this design. **(b) is not waivable** until they are.

`SpecMiss { spec, at }` cannot separate (a) from (b): `spec` is the
specialisation key the row would have had, or the nearest written template,
or the translation unit (`ast.md` §18.9.4, lines 9010-9024).

**Kiln ask K1 (small): `SpecMiss` gains a frame class**: discarded attempt
without key / repeat of a committed key / key-less frame / instantiation /
unknown. Kiln knows the frame at every site that notes a miss.

Stage 2 rule, once K1 exists: an operand unit whose only cause is
`kiln/spec-row-miss`, all of whose misses are of class (a), present on both
sides with equal digests, is waivable; and the observer has no relaxed pair
(step 2r) whose pattern's template is the `spec` of a waived miss.
"Unknown" is (b).

Why this matters soon: Kiln main's WP-4665 records a `SpecMiss` for a
repeat that has no ordinary specialisation row (`ast.md` §18.14.3). At the
next pin move those are new `kiln/spec-row-miss` causes of class (a). Without
K1 they block the tier, and unit 5 comes back through the side door.

## 5. Curve effect (forecast from the cause split; nothing was run)

Base: 151 files; verified 6 (8 pending); 86 `verify_rejected`; 42
indeterminate. All 128 unverified files carry W1 causes.

**Of the 42 indeterminate.** `kiln/spec-row-miss` is in 36 of 42 and is not
W1. So **at most 6** reach the tier in stage 1. Slip's own causes also sit
in this group (destructor-name 8, key/local-ref 2, spelling/arg 1); their
overlap with those 6 is not in the split, so the realistic range is **3 to
6** today, 6 once Slip's own causes are fixed. In WP-332's frozen table the
files with accounting causes only were of the small arithmetic kind
(DivisionByConstantInfo, MathExtras, IntEqClasses).

**Of the 86 rejected.** A rejected file can enter the tier only when its
determinate findings are gone. 32 have Slip-only determinate groups (DIR,
VIP, SUBATT); 6 are Kiln-only (BYSTMT); 48 are both (they need units 1 and
2). After Slip's false rejects are fixed, the 32 become indeterminate files
like the 42. At the same rate (6 of 42) that is **about 4 or 5**; the real
split is unknown until the fixed run, and could be 0 to about 10.

**Totals.**

| State | Files reaching `verified` or the tier | Kiln work on the path |
|---|---|---|
| Today | 6 (+8 pending) | |
| Tier, stage 1, Slip fixes | about 7 to 11 more | none |
| + unit 6 (spec-row-miss residue), or K1 for its class (a) part | up to 74 more (42 + 32) | 6 (and K1) |
| + units 1 (FP) and 2 (BYSTMT) | up to all 128 | 1, 2, 6 |
| Same reach without the tier | | 1, 2, 6 **and** 4, 5, 7 |

The upper bounds assume unit 6 removes the class (b) misses and that no
cause now masked behind a W1 cause (S1) turns out to be a reader failure;
S1 will show how many do. Expect some.

Two things follow. First, the tier is not a quick gain: the binding
constraint after it is unit 6, then 1 and 2. Second, it is still the right
cut: `unaccounted` is in 128 of 128 files and `diverged` in 40 of 42, and
those are the causes with no closed obligation set (kiln-cut-fable.md
quoting Kiln's own design note). Without the tier, no file with any
standard-library substitution reaches a verdict until Kiln's accounts reach
zero for every leaf.

## 6. Recommendation and the Kiln cut

**Adopt with conditions R1-R6, S1-S5, stage 1 first; ask Kiln for K1; put
the definition change to the operator in plain words** (what is proved:
same program, same emitted entities, every recorded name; what is not:
names inside substitutions that Kiln did not record; both numbers always
shown).

Kiln cut, against kiln-cut-fable.md's ranked list:

- **Park 4** (leaf accounts to zero), **5** (comparable variants for
  diverged keys) and **7** (WP-4774, a key for non-dependent partial
  selection). They stop being blockers for a verdict and become evidence
  quality for the `verified` tier: each one, when it lands, moves files
  from the tier up to `verified`. They are not cancelled.
- **Keep 0, 1, 2, 3, 6, 8, 9.** The list is 0, 1, 2, 3, 6, 8, 9, as the
  review said, with two edits:
  - **Unit 3 (census)** also reports, per file: misses by frame class,
    accounts of `None`, and the leaves behind the W1 causes. It is now the
    measurement that says how far each file is from `verified`, not a gate.
  - **K1** is added, next to unit 6. It is a field, not an accounting
    programme.
- Unit 6 becomes the top gating Kiln unit for the indeterminate group,
  with 1 and 2 for the rejected group.

Slip side, in order: S1 and S2 (small, trusted base, one package), the
masking audit of S5, then S3 and S4. The tier is not shown on the curve
before the masking audit passes.

**What would sink this after adoption.** A masking-audit fixture, or any
later `wrong`, in which a moved name in an unrecorded substitution lookup
changes generated code with every program unit equal and no emitted unit
one-sided. That would be a counterexample to Claim T. None is known; WP-153
§1 searched this space and found only the forced-instantiation channel.

## 7. Kiln main against Slip's pin

Slip pins f03c0ef95. Kiln main (62627168c) now holds, from the approved
stack of unit 0:

- **WP-4670** (PR 5): carries that are still dependent fail closed, with
  verifier checks. More keys will report an incomplete account.
- **WP-4761**: rows for the `operator->` of a pseudo-destructor, and a carry
  verifier. Removes some misses.
- **WP-4665**: divergence detection now covers skipped and shadowed repeats
  of concrete and dependent keys, including Satisfaction and PartialMatch;
  uncovered bindings are re-marked; a repeat with no ordinary row records a
  `SpecMiss` (`ast.md` §18.14.3). `subst_diverged` adds one to a numeric
  account when first set (`ast.md` lines 12482-12483).

Effect at the next pin move: `diverged`, `unaccounted` and
`kiln/spec-row-miss` counts go **up**, because Kiln now admits more of what
it does not record. Under `verified` alone the curve would get worse with
no change in Slip or in the migrated code. Under the tier the first two are
W1 and cost nothing; the third is the reason for K1.
