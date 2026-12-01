# Kiln batch for Thursday 2026-12-03

Everything Slip asks of Kiln when it thaws, in priority order, with the migration first. Written 2026-11-30 from the structural audit of that day (§5, §6), the [workaround ledger](kiln-workarounds.md) and the coordinator's list of owed items. Kiln pins: Slip's was `fd3b10ed0`; PR #61 moved it to `fba458ceb`, and WP-218 moves it to `76435783a` (the 1.4.0 release candidate, Kiln main when this was written).

"Migration" means the operator's namespace move on real code; LLVM is the stand-in corpus.

## Sent early or staged at Kiln

| # | Item | Kiln WP | Status | Migration |
|---|---|---|---|---|
| 1 | Kiln WP-3717's gate drops the definition-context `operator co_await` set for `co_await e` and `co_yield e`, and the `->*` fold. Ledger rows 1 and 2 (PR #61 fix rounds 2 and 3). | WP-3842 | Staged, **first** in Kiln's Thursday queue (kiln-helper, 2026-11-30 11:42). A 1.4.0 known issue. **At `76435783a` (WP-218):** the `co_await` / `co_yield` part is fixed by Kiln WP-3805 (row 1's gate no longer fired; WP-218 fix round 1 deleted it and row 1); the `->*` fold (row 2) remains for WP-3842. | Yes: Slip says equal for pairs clang distinguishes, until the row's gate refuses. |
| 2 | ADL set defects WP-191 K1 (converted operands), K2 (`co_await` rows), K3 (member operator rows) and K5 (`explicit(bool)` rows). [KR16](KR16-operator-rows.md), first part. | WP-3789, WP-3790, WP-3791, WP-3794, all on Kiln main | Sent 2026-11-30 13:1x (early, operator's go). kiln-helper had already said at 12:58 that these landed. The action is the pin move (item 5), done by WP-218; re-probe results there. | Yes: the trusted run reads Kiln's ADL set. |
| 3 | The lex record (design 10 §7), with the per-opening written `inline`. [KL1](KL1-lex-record.md), [KR19](KR19-small-accessors.md) item 9. | WP-3840 (per kiln-helper; to confirm for this send) | Sent 2026-11-30 13:1x (early, operator's go). Fable design at Kiln after the 1.4.0 gate; it comes to Slip for review. | Written `inline`: fails open in Slip (ledger row 37), so the migration needs it or a refusal. Lex record: no (callers refuse). |
| — | Lexer defects K2, first batch: a splice followed by `\n\r`, and `*\`, NUL, `\n`, `/` closing a block comment (design 10 §7). | WP-3841 | Staged. | No |

## Not requests: the pin moves

| # | Move | Removes |
|---|---|---|
| 4 | **PR #61** to `fba458ceb`. It brings WP-3728 (skipped inclusions), WP-3735 (K1, `__typeof_unqual__`), WP-3717 and WP-3775 (operator lookups at the pattern), WP-3718 (KG3), WP-3720 (KG5) and WP-3785 (template-id ADL bit). | Done: rows 5 and 21 deleted, row 14 narrowed to its KR15 remainder (PR #61). It narrows rows 15, 19 and 24. Merged. |
| 5 | **Then to Kiln main**, the 1.4.0 release or `76435783a`. It brings WP-3782 (friend head refs), WP-3789 to WP-3791 and WP-3794 (ADL defects; K6, K-e1), WP-3799, WP-3806 and WP-3825 (K-b, K-l), WP-3800 (K9) and WP-3828 (computed inclusion rows). At that pin: re-run the WP-191 reproductions, re-probe ledger row 8 (`found` keeps the using-shadow for a specialization, which Kiln says works) and 175's N-K5 (`rf(dep::W<legacy::TT>{})`). | **Done (WP-218, pin `76435783a`).** Ledger rows 4, 6, 7 and 33 deleted; but K-f1 is fixed only for a non-template class and the out-of-class `template <> template <>` form, not in a class template (WP-218 review WA-1; ledger row 53, item 28); row 9 deleted (WP-218 fix round 3: the four `adl_set_k*` tests pass; its last clause is row 42's). Re-probes with `kiln -fkiln-dump-written-refs`: K1 (`{n4}`/`{X}`; through a base `{n1, ::}`/`{D1, B}`), K2 (`co_await` spec row carries `{d}`/`{Aw}`), K3 (member row carries `{m}`/`{S}`), K5 (rows on `K<int>::K<lib::A>` and the guide), K6 and K-e1 (as clang) all fixed; row 8 fixed (`found` is the shadow in `legacy`; the blanket tie is now Slip debt); 175's N-K5 fixed (`adl-ns` `dep, legacy`). New: ledger row 51 (WP-3781, fails closed) and row 52 (item 27); from WP-218's review, rows 53 (item 28) and 50 (item 29); from its re-checks, row 55 (item 31). |

## For Thursday, in priority order

| # | Request or defect | Size | Migration | Ledger rows |
|---|---|---|---|---|
| 6 | [KR14](KR14-lookup-stop-scope.md): the stop scope, and how each declaration was made visible, on definition-context found sets. | M | On the operator's migration path. Not on LLVM. | 22 |
| 7 | **214 defect 1**: Kiln looks a non-dependent mem-initializer-id up again on each instantiation, where clang binds it at the definition. Reproduction below. | Defect | Yes: a wrong base is initialized after a move that changes what the name finds at instantiation. | none (Slip pins it as known; no workaround) |
| 8 | **192 WB2**: `Ast::first` does not chain namespace-alias redeclarations. `namespace X { struct P { int v = 1; }; } namespace GL = X; namespace GL = X; int u() { return GL::P{}.v; }`: `first(D2) == D2`; wanted `D1`. | S to M | Over-grouping only (Slip groups aliases itself). | 50 |
| 9 | [KR15](KR15-skipped-inclusions.md): after WP-3728, resolving a skipped header name (a design question), skipped header-unit imports, and a sequence stamp across `PpRecord` tables. | M | Decides limit (iii) on the operator's code. Not on LLVM. | 14, 15, 16 |
| 10 | [KR18](KR18-friends-at-the-pattern.md): friends resolved at the pattern, `[namespace.memdef]/3` targets, `instantiated_from` for friends; confirm WP-3782's coverage. Item 2 is now also ledger row 51 (WP-218: since Kiln WP-3781 a pattern's unqualified friend class template records no declaration it redeclares; 34 pairs fail closed). | M | No (two `llvm::` friends). libc++ friends over-refused. | 10, 32, 34, 41 (7 and 33 retired by WP-218) |
| 11 | [KR16](KR16-operator-rows.md), second part: `ExprId`, kind and extent on operator rows. | M | No (unconsumed today); deletes 863 lines of a second ADL set. | 30 |
| 12 | [KR20](KR20-use-site-record.md): `DeclFlags::USED` as a stated contract (which odr-uses set it, implicit ones included), so Slip can drop its use scan. A per-file use-site record is optional: S2 needs only the per-TU bit, since the fold takes the union. Slip cross-checks `USED` since WP-217, and a use the scan misses is attributed to the main file (fix round 1). | S | Yes on the operator's code: until then, the scan's over-reads keep classes under the old root needlessly. | 13 |
| 13 | [KR17](KR17-punctuation-locs.md): `Loc`s of brackets, separators, the mem-initializer `:` and statement `;`. | M | No; blocks API-D1b and the script's `arguments_as_written`. | 25, 40 |
| 14 | [KR19](KR19-small-accessors.md) items 1 to 8 and 10 to 12: name token span, evaluation context, `local_extern` (WP-2080), parameter to template, operator lookup name, `#embed` rows, `macro_live_at`, members by name, KG1 string pieces, the mem-initializer decision (lowest), and definition-ness for every declaration kind. | S each (2, 7, 8: S or M) | No | 11, 12, 18, 19, 23, 24, 26, 35, 39, 43 |
| 15 | **214 defect 2**: Kiln accepts an ambiguous mem-initializer-id that clang rejects. Reproduction below. | Defect (accepts-invalid) | No | none |
| 16 | **PR #61 N-g, "K-1 family"**: a friend head with a requires-expression in a constrained parameter gives a false "type constraint differs in template redeclaration". Reproduction below; variants m1 to m6, `aliasI`, `bad`, `fcast` and `inlq` are with the coordinator (review of PR #61, round b). | Defect (rejects-valid) | No (Slip fails closed) | none |
| 17 | **185 question**: does every `RecoveryExpr` carry `ExprDeps::ERROR`? `kiln_ast::is_erroneous_operand` describes a `RecoveryExpr` over error-free operands, which suggests not. Slip needs the invariant stated, or a flag. | Question | No | none |
| 18 | **Kiln WP-3696** (unqualified lookup at a written position): design on Kiln branch `ext/design-3696` (`d127ee354`), proposal only. Slip's use: the rename capture check, and the larger form of KR19 item 8. Slip should answer its open questions (§8 there). | L | No (rename, not the move) | 36 |
| 19 | **Accepts-invalid**, low: Kiln accepts `W<Ts...>(t)...` (from WP-214 fix round 2). | Defect | No | none |
| 20 | ~~K-e1 reproductions~~: not needed for K-e1, fixed at `76435783a` (WP-3794; WP-218 re-probed it). K-f1 is fixed only outside class templates; its class-template part is item 28, so Kiln WP-3812 stays open for it. | — | No | none (4 retired; 92 for K-f1's rest) |
| 21 | **Kiln WP-3824**, the list of shapes where Kiln and clang knowingly differ: accepted, in Kiln's queue. Slip reads it when it lands. | — | No | none |
| 22 | [KR21](KR21-buffer-kind.md): the kind of a buffer (a file, the predefines buffer, `<stdin>`, the scratch space, a module's copy of a file), set when Kiln makes it. Low priority. | S | No | 41 |
| 23 | **PR #61 fix round 3, two clang/Kiln differences** (low; Slip is conservative on both, no wrong equal). (a) **Range-for `!=`:** clang 19 selects `::operator!=` on both sides of the pair; Kiln's `by_stmt` follows the definition context, so Slip says `Changed`. (b) **`co_await` with a non-dependent promise** (shapes `ndp_await`, `glam_ndp`, `ndp_nondep_operand`): clang looks the operator up again in `getCurScope()` in its `TransformCoawaitExpr` (a clang FIXME); Kiln follows the definition context, and Slip refuses. **Question:** which does Kiln intend to match? | Question | No | none |
| 24 | **G-1: `Ast::symbol_mentions(d) -> &[DeclId]`**, the class, enumeration and template entities that appear in `d`'s mangled name. Class: a moving unit named in the mangled name of a symbol defined outside the plan. S2's kind 2 never ties a moving unit to the symbols that mention it, inside `--from` and outside it. Slip also needs WP-3867's `Elsewhere` answer and `USED`, and a symbol key for entities outside `--from` (Kiln's mangled-name digest would do). Reproduction below. | S to M | Yes: fails open (a link error naming the symbol); about 0 on LLVM `lib/Support`, more on plans that leave out the libraries that define declared functions. | 44 |
| 25 | [KM1](KM1-members-after-a-specialisation.md) (WP-221): after an explicit specialisation's definition completes a declaration made in an earlier opening, Kiln lists the specialisation and every later declaration of the opening in the earlier opening (`members`, `lexical_ctx`), and none in this one. The member-function trigger is the worst case, not the only one (WP-221 review, finding 4): in the control with no member function (`template <> struct C<char> { int x; };`), `C<char>`'s definition is still missing from `members(N2)`. The specialisation's definition reuses the `DeclId` whose lexical context is `N1`, whereas a plain class's redeclaration is listed in `N2`. Only `g` and the declarations after it are listed correctly there. | Defect | Yes on libc++ (every TU including `<string>` refuses); not on LLVM. | 46 |
| 26 | **WP-221 review, finding 2: the file range a declaration's text occupies.** `editable_file_range` returns, for an end written by a macro, either the argument spelling or the whole invocation, and Slip cannot tell which. Wanted: the file range a declaration's text occupies, every macro invocation it touches included whole; or the current range plus a tag saying which kind it is. `#define PAIR(a, b) a b` then `PAIR(struct A { int v; };, struct B { int w; };)`: `A` and `B` get their argument spellings, so their union holds neither `PAIR(` nor `)`. | S | No (harmless while each argument expands once; test `render_wp221_argument_spelled_spans`) | none |
| 27 | **WP-218: no row for an `explicit(expr)` operator decided while synthesizing an alias template's guide.** WP-3794 records no `SpecRef` row for a condition that becomes non-dependent during alias-guide synthesis (`written_spec_key()` is `None` under `BuildingDeductionGuides`), and no main row records it, so the ADL lookup deciding the alias guide's explicitness is recorded nowhere. Reproduction in the ledger row. Ask: a row keyed on the alias guide's specialization. | S to M | Not on LLVM; fails open in `slip_kiln`'s unconsumed operator walk | 91 |
| 28 | **WP-218 review WA-1, urgent (a wrong answer): K-f1 in a class template.** Kiln drops the explicit-specifier of a CWG727 in-class explicit specialization of a constructor template in a class template (dependent `explicit(...)`, non-dependent, and plain `explicit`): `template <class T> struct W { template <class U> explicit(sizeof(U) > 1) W(U) {} template <> W(short) {} };` then `static_assert(!__is_convertible(short, W<int>));` holds in clang 19 and fails in Kiln (`.build/review-218/clang/kf1v.cpp` Q1, Q3, Q4). The specialization is recorded as a plain constructor (no `spec_info`, no `templ_link`; `kiln_sema/src/class/special/declare.rs` about line 539 skips the explicit-specialization path when in-class and in a template). Variants (WP-218 FR1): also wrong in a nested class template, a member class template of a non-template class, a partial specialization, and a non-template class nested in a class template; Kiln also accepts the same in-class specialization of a conversion function template, which clang 19 rejects. Ask: keep the specialization's `spec_info` (`ExplicitSpecialization`) and the primary's explicit-specifier. No Slip guard is possible: nothing in the records tells the shape. | S to M | Yes: a wrong answer (`changed v` missed); no guard | 92 |
| 29 | **WP-218 review SF-1: a reference to a variable template specialization typed with the bare CTAD placeholder.** `template <class T> struct H2 { H2(T) {} }; template <class T> inline H2 vt2 = T{}; auto *use = &vt2<int>;` (also a static data member template): the specialization's declared type is deduced (`H2<int>`), but the `DeclRefExpr` `vt2<int>` has `DeducedTemplateSpecialization` with `deduced` `None`; clang 19 types it `H2<int>`, and `sizeof(vt2<int>)` errors in Kiln (`.build/review-218/clang/vt.cpp`, `ksm3.cpp`). Ask: type the reference with the specialization's deduced type. Slip refuses the TU meanwhile (ledger row 54). | S | Fails closed (whole TU) | 93 |
| 30 | **WP-218 review b MF-1: CTAD through a template template parameter in a pattern is typed with an undeduced, not a dependent, placeholder.** `template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };` then `template <template <class> class TT> auto mk(int i) { return TT(i); }`: the pattern's `TT(i)` (a `CXXUnresolvedConstructExpr`; also `TT{i}`, `new TT(i)`, `TT(a...)`, and in `decltype` and requires-expressions) has `DeducedTemplateSpecialization` with `deduced` `None`. Kiln's other dependent placeholders (generic lambdas, `decltype(auto)`, abbreviated templates, class-type NTTPs, a dependent CTAD functional cast `H2(t)` or `H2{t}`, a `CXXUnresolvedConstructExpr`) have `deduced = QualType::DEPENDENT`; a dependent CTAD in a new-expression, `new H2(t)`, does not (item 31; WP-218 re-check c N-1). The code is valid and the instantiation is right (`mk<H2>(1)` is `H2<int>` in clang 19 and Kiln). libc++ 19's `ranges::to` (`__ranges/to.h`, `_Deducer`) has the shape, so every C++23 TU with `<ranges>` holds it. Ask: give a dependent `TT(args)` the type `deduced = DEPENDENT`. Slip's row-54 guard reads only `DeclRefExpr` and `MemberExpr` since WP-218 fix round 2, so it no longer trips on this; the request makes the records uniform. `new TT(i)` is the exception: Kiln binds it right (it is type-dependent there), but row 55's guard reads every new-expression's allocated type and refuses the TU (WP-218 fix round 3; none on libc++ 19 `<ranges>`, `<format>`, `<algorithm>`). | S | No (Slip no longer refuses it; `new TT(i)` is over-refused by row 55) | 54 (its narrowing), 55 |
| 31 | **WP-218 re-check c WA-1, urgent (a wrong answer): a pattern's dependent CTAD in a new-expression is not dependent.** `template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };` then `long pick(const void *);`, on side B only `int pick(H2<int> *);`, then `template <class T> auto f(T t) { return pick(new H2(t)); }` and `auto use = f(1);`: clang 19 has `use` as `long` on side A and `int` on side B; Kiln has `long` on both, with no error (`.build/review-218/c/clang/newctad.cpp`). **Cause:** Kiln records the pattern's `new H2(t)` and `new H2{t}` with `NewExtra::allocated_ty` a `DeducedTemplateSpecialization` with `deduced` `None` (and type `H2 *` over it), where it should be `QualType::DEPENDENT`; the new-expression is then not type-dependent (its `ExprDeps` lack `TYPE`), so the call around it is bound when the template is defined, not when it is instantiated. The same record is review b's N-1: in `f<int>` Kiln deduces `auto *p = new H2(t)` (and `auto p`) from the pattern's placeholder and rejects valid code ("cannot initialize a variable of type 'H2 *' with an rvalue of type 'H2<int> *'"; `.build/review-218/b/clang/q2.cpp` V=3). **Shapes** (WP-218 fix round 3, `.build/impl-218-fr3/v/newctad.cpp`, each checked with clang 19): wrong answers with no error in a call argument, with braces, with the overload declared after the template, in `decltype`, in `sizeof`, in a placement new, in a braced-init list argument, in a generic lambda, in a class template's member function, with `new const H2(t)`, through `*new H2(t)`, with an alias template (`new HA(t)`), nested (`new H2(new H2(t))`), parenthesized (`pick((new H2(t)))`) and in a default argument; rejects-valid in a concept's requires-expression (`need(new H2(t))`), in a SFINAE return type and in a functional cast to a class (`P(new H2(t))`). A dependent functional cast `H2(t)` is `DEPENDENT` and right; a non-dependent `new H2(1)` is deduced and right. **Ask:** record a dependent `new C(args)` / `new C{args}`'s allocated type as a placeholder with `deduced = QualType::DEPENDENT` (as item 30 asks for `TT(args)`), so the new-expression is type-dependent, and deduce at the instantiation. Slip refuses the TU meanwhile (ledger row 55, `kiln/new-ctad-undeduced`); `indeterminate/_/wp218-fr3-new-ctad-refused` and `indeterminate/_/wp218-fr2-n1-new-ctad-in-template` pin it, and `differ/_/wp218-fr3-new-ctad-wa` (pending) is the test for after the fix. | S | Yes: fails open (a wrong answer) without row 55's refusal; fails closed (whole TU) with it | 55 |
| 32 | **WP-218 fix round 3: Kiln rejects CTAD in a parenthesized new type-id** (Kiln WP-3917). `template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };` then `template <class T> auto f(T t) { return new (H2)(t); }`: Kiln errors "use of class template 'H2' requires template arguments" and "expected a type"; clang 19 accepts it, and also `auto p = new (H2)(1);` outside templates with `p` as `H2<int> *`, which Kiln rejects too (WP-218 fix round 4) (`.build/impl-218-fr3/v/newctad.cpp` V=17, `w17n.cpp`). GCC 14 rejects the form; clang 19's reading is the one Slip asks for. Kiln accepts `new (const H2)(t)` in a pattern, but records it like item 31's shapes (`deduced` `None`) and picks the other overload under `-DPROOF` (re-check d R2); row 55 refuses it, and kiln-helper says it is right once Kiln #1037 (WP-3880(a)) lands. Tests: `reach::tests::wp218_fr2_row93_gate_shapes` pins both W17 shapes as rejected today (`kiln_rejects`; it fails when Kiln accepts one: move the pattern's to row 55's table, `trips51`) and has R2 in `trips51`. Ask: accept a deduced class type in a parenthesized new type-id ([expr.new]/2). | Defect (rejects-valid) | No (fails closed) | none (row 55 for R2) |
| 33 | **WP-218 fix round 3: Kiln accepts a parenthesized declarator with a deduced class type.** `template <class T> inline H2 (vt2p) = T{};` and `struct SM { template <class T> static inline H2 (v) = T{}; };` (each used as `&vt2p<int>`), `template <H2 (v)> constexpr auto get();`, and `H2 (h) = t;` in a function template: clang 19 rejects each ("cannot use parentheses when declaring variable with deduced class template specialization type", [dcl.type.class.deduct]/2); Kiln at the pin accepts the variable templates and the local with 0 errors and records the variable's type as the bare `DeducedTemplateSpecialization` (no `Paren` sugar; `deduced` `None` for the variable templates, so row 54 refuses them) (`.build/impl-218-fr3/v/paren.cpp`, `paren2.cpp`, Kiln probe `zz_fr3_paren.rs`). Test: `reach::tests::wp218_fr2_row93_gate_shapes` (FR3-P0, FR3-P1 in row 54's table; move them to the rejected handling when Kiln diagnoses them). Ask: diagnose a parenthesized declarator whose type is a deduced class type. | Defect (accepts-invalid) | No (row 54 refuses the variable templates; the local is the same program on both sides) | 54 |

### Reproductions for items 7, 15, 16 and 24

214 defect 1. clang 19 prints `P=1 Q=0`; Kiln's `S<T1>::S()` initializes `Q`:

```cpp
#include <cstdio>
struct P { int w = 0; P() {} P(int) { w = 1; } };
struct Q { int w = 0; Q() {} Q(int) { w = 2; } };
struct T1 : virtual P { typedef Q P; };
template <class T> struct S : T, virtual P, Q { S() : P(1) {} };
int main() { S<T1> s; std::printf("P=%d Q=%d\n", static_cast<::P&>(s).w, static_cast<Q&>(s).w); }
```

214 defect 2. clang 19: "member 'PP' found in multiple base classes of different types"; Kiln accepts:

```cpp
struct P { P() {} P(int) {} };
struct Q { Q() {} Q(int) {} };
struct M1 { typedef P PP; };
struct M2 { typedef Q PP; };
namespace N { template <class T> struct S : M1, M2, P, Q { S() : PP(1) {} }; }
N::S<int> s;
```

PR #61 N-g (a). clang and gcc accept; Kiln: "type constraint differs in template redeclaration":

```cpp
template <class X, bool F> concept CB = F;
struct O {
  template <class U, CB<requires(U a) { a; a; }> V> struct In;
  template <class W> struct S {
    template <class U, CB<requires(U a) { a; a; }> V> friend struct O::In;
  };
};
O::S<char> inst;
```

The one-requirement form with a non-dependent parameter (`requires(int i) { i; }`) fails the same way.

G-1 (item 24; re-check d of WP-217-I). A library outside the plan, built against the old header and not rebuilt, defines `g`. clang++-19 with only `X` renamed to `acme`: the post-image object has `U legacy::g(acme::X)` and the link fails. Slip keeps `legacy::g` (it is declared only) and moves `legacy::X`:

```cpp
// h.h
namespace legacy { struct X { int v; }; int g(X); }
// u.cpp (the plan)
#include "h.h"
int main() { return legacy::g(legacy::X{1}); }
// lib.cpp (outside the plan)
#include "h.h"
int legacy::g(X x) { return x.v - 1; }
```

Wanted: `symbol_mentions(g) == [legacy::X]`. Outside `--from` the same holds for `void g(legacy::X)` (`U g(acme::X)`), `struct O { static int take(const legacy::X &); }`, and the members of `extern template struct V<legacy::X>`. A non-template function's return type and an `extern "C"` function's signature are not mangled, so `legacy::X *mk();` mentions nothing.

## Withdrawn

**Review-175 round k, "Kiln finding 2": Kiln's ADL set lacks the inline-namespace closure, or the namespaces of template template arguments.** Withdrawn: it is false at Slip's pin.
- **The claim.** For `rf(dep::W<legacy::TT>{})`, Kiln's associated set misses `legacy` (the template template argument's namespace). For a class in an inline namespace, it misses the enclosing namespace.
- **The code at `fd3b10ed0`.** In `kiln_sema/src/overload/adl.rs`, `assoc_namespace` (about 68-87) adds an inline namespace's enclosing namespace, and a namespace's inline children ([basic.lookup.argdep]/3). `assoc_args` (about 145) handles `ArgView::Template`: the template template argument's namespace, and its class if it is a member. `kiln_sema/src/written_refs.rs:947` builds the written row's `AdlSet` from the same `AssocSet`.
- **The probes**, with the `kiln` binary built at `fd3b10ed0` (`-std=c++20 -fsyntax-only -fkiln-dump-written-refs`):
  - The finding's own reproduction gives `'f' -> legacy::f<dep::W<legacy::TT>> … how=adl adl-ns=dep,legacy adl-cls=dep::W`.
  - `namespace legacy { inline namespace v1 { struct A {}; } int rf(A) { return 1; } } int g() { return rf(legacy::v1::A{}); }` gives `'rf' -> legacy::rf … how=adl adl-ns=legacy::v1,legacy adl-cls=legacy::A`.
- **Where the finding came from.** It was inferred from Slip's `relocate/keyless.rs`, which reads `classes()` and `enums()` and never `namespaces()` (ledger row 9, deleted by WP-218 fix round 3 since WP-217 reads `namespaces()`). That is a Slip defect. kiln-helper also answered on 2026-11-29 (batch 11, item 4) that this already works.

## Pending elsewhere

- `udir_refs_by_hi` and `is_local_decl`: pending with WP-195 FR2, which adds them on its branch.
- Already done at Kiln: `namespace alignas(8)` is diagnosed (WP-3831). The friend-head rejects-valid regression is fixed (WP-3782).
