# Kiln batch for Thursday 2026-12-03

Everything Slip asks of Kiln when it thaws, in priority order, with the migration first. Written 2026-11-30 from the structural audit of that day (§5, §6), the [workaround ledger](kiln-workarounds.md) and the coordinator's list of owed items. Kiln pins: Slip's is `fd3b10ed0`. PR #61 moves it to `fba458ceb`. Kiln main was `76435783a` (the 1.4.0 release candidate).

"Migration" means the operator's namespace move on real code; LLVM is the stand-in corpus.

## Sent early or staged at Kiln

| # | Item | Kiln WP | Status | Migration |
|---|---|---|---|---|
| 1 | Kiln WP-3717's gate drops the definition-context `operator co_await` set for `co_await e` and `co_yield e`, and the `->*` fold. Ledger rows 1 and 2 (PR #61 fix rounds 2 and 3). | WP-3842 | Staged, **first** in Kiln's Thursday queue (kiln-helper, 2026-11-30 11:42). A 1.4.0 known issue. | Yes: Slip says equal for pairs clang distinguishes, until the row's gate refuses. |
| 2 | ADL set defects WP-191 K1 (converted operands), K2 (`co_await` rows), K3 (member operator rows) and K5 (`explicit(bool)` rows). [KR16](KR16-operator-rows.md), first part. | WP-3789, WP-3790, WP-3791, WP-3794, all on Kiln main | Sent 2026-11-30 13:1x (early, operator's go). kiln-helper had already said at 12:58 that these landed. The action is the pin move (item 4). | Yes: the trusted run reads Kiln's ADL set. |
| 3 | The lex record (design 10 §7), with the per-opening written `inline`. [KL1](KL1-lex-record.md), [KR19](KR19-small-accessors.md) item 9. | WP-3840 (per kiln-helper; to confirm for this send) | Sent 2026-11-30 13:1x (early, operator's go). Fable design at Kiln after the 1.4.0 gate; it comes to Slip for review. | Written `inline`: fails open in Slip (ledger row 37), so the migration needs it or a refusal. Lex record: no (callers refuse). |
| — | Lexer defects K2, first batch: a splice followed by `\n\r`, and `*\`, NUL, `\n`, `/` closing a block comment (design 10 §7). | WP-3841 | Staged. | No |

## Not requests: the pin moves

| # | Move | Removes |
|---|---|---|
| 4 | **PR #61** to `fba458ceb`. It brings WP-3728 (skipped inclusions), WP-3735 (K1, `__typeof_unqual__`), WP-3717 and WP-3775 (operator lookups at the pattern), WP-3718 (KG3), WP-3720 (KG5) and WP-3785 (template-id ADL bit). | Done: rows 5 and 21 deleted, row 14 narrowed to its KR15 remainder (PR #61). It narrows rows 15, 19 and 24. |
| 5 | **Then to Kiln main**, the 1.4.0 release or `76435783a`. It brings WP-3782 (friend head refs), WP-3789 to WP-3791 and WP-3794 (ADL defects; K6, K-e1), WP-3799, WP-3806 and WP-3825 (K-b, K-l), WP-3800 (K9) and WP-3828 (computed inclusion rows). At that pin: re-run the WP-191 reproductions, re-probe ledger row 8 (`found` keeps the using-shadow for a specialization, which Kiln says works) and 175's N-K5 (`rf(dep::W<legacy::TT>{})`). | Ledger rows 6, 7 and 33. Most of row 4 (K-f1 remains). The Kiln part of row 9. |

## For Thursday, in priority order

| # | Request or defect | Size | Migration | Ledger rows |
|---|---|---|---|---|
| 6 | [KR14](KR14-lookup-stop-scope.md): the stop scope, and how each declaration was made visible, on definition-context found sets. | M | On the operator's migration path. Not on LLVM. | 22 |
| 7 | **214 defect 1**: Kiln looks a non-dependent mem-initializer-id up again on each instantiation, where clang binds it at the definition. Reproduction below. | Defect | Yes: a wrong base is initialized after a move that changes what the name finds at instantiation. | none (Slip pins it as known; no workaround) |
| 8 | **192 WB2**: `Ast::first` does not chain namespace-alias redeclarations. `namespace X { struct P { int v = 1; }; } namespace GL = X; namespace GL = X; int u() { return GL::P{}.v; }`: `first(D2) == D2`; wanted `D1`. | S to M | Over-grouping only (Slip groups aliases itself). | 3 (on `wp/192-fr2`) |
| 9 | [KR15](KR15-skipped-inclusions.md): after WP-3728, resolving a skipped header name (a design question), skipped header-unit imports, and a sequence stamp across `PpRecord` tables. | M | Decides limit (iii) on the operator's code. Not on LLVM. | 14, 15, 16 |
| 10 | [KR18](KR18-friends-at-the-pattern.md): friends resolved at the pattern, `[namespace.memdef]/3` targets, `instantiated_from` for friends; confirm WP-3782's coverage. | M | No (two `llvm::` friends). libc++ friends over-refused. | 10, 32, 34 (7 and 33 by pin move) |
| 11 | [KR16](KR16-operator-rows.md), second part: `ExprId`, kind and extent on operator rows. | M | No (unconsumed today); deletes 863 lines of a second ADL set. | 30 |
| 12 | [KR20](KR20-use-site-record.md): `DeclFlags::USED` as a stated contract (which odr-uses set it, implicit ones included), so Slip can drop its use scan. A per-file use-site record is optional: S2 needs only the per-TU bit, since the fold takes the union. Slip cross-checks `USED` since WP-217, and a use the scan misses is attributed to the main file (fix round 1). | S | Yes on the operator's code: until then, the scan's over-reads keep classes under the old root needlessly. | 13 |
| 13 | [KR17](KR17-punctuation-locs.md): `Loc`s of brackets, separators, the mem-initializer `:` and statement `;`. | M | No; blocks API-D1b and the script's `arguments_as_written`. | 25, 40 |
| 14 | [KR19](KR19-small-accessors.md) items 1 to 8 and 10 to 12: name token span, evaluation context, `local_extern` (WP-2080), parameter to template, operator lookup name, `#embed` rows, `macro_live_at`, members by name, KG1 string pieces, the mem-initializer decision (lowest), and definition-ness for every declaration kind. | S each (2, 7, 8: S or M) | No | 12, 18, 19, 23, 24, 26, 35, 39, 43 (row 11 deleted by WP-219: Slip calls `Ast::is_block_scope_extern`) |
| 15 | **214 defect 2**: Kiln accepts an ambiguous mem-initializer-id that clang rejects. Reproduction below. | Defect (accepts-invalid) | No | none |
| 16 | **PR #61 N-g, "K-1 family"**: a friend head with a requires-expression in a constrained parameter gives a false "type constraint differs in template redeclaration". Reproduction below; variants m1 to m6, `aliasI`, `bad`, `fcast` and `inlq` are with the coordinator (review of PR #61, round b). | Defect (rejects-valid) | No (Slip fails closed) | none |
| 17 | **185 question**: does every `RecoveryExpr` carry `ExprDeps::ERROR`? `kiln_ast::is_erroneous_operand` describes a `RecoveryExpr` over error-free operands, which suggests not. Slip needs the invariant stated, or a flag. | Question | No | none |
| 18 | **Kiln WP-3696** (unqualified lookup at a written position): design on Kiln branch `ext/design-3696` (`d127ee354`), proposal only. Slip's use: the rename capture check, and the larger form of KR19 item 8. Slip should answer its open questions (§8 there). | L | No (rename, not the move) | 36 |
| 19 | **Accepts-invalid**, low: Kiln accepts `W<Ts...>(t)...` (from WP-214 fix round 2). | Defect | No | none |
| 20 | **K-e1 reproductions**, if kiln-helper asks (folded into WP-3794 part 3); with the coordinator from WP-191 fix round 5. K-f1 is Kiln WP-3812, not on Kiln main. | — | No | 4 |
| 21 | **Kiln WP-3824**, the list of shapes where Kiln and clang knowingly differ: accepted, in Kiln's queue. Slip reads it when it lands. | — | No | none |
| 22 | [KR21](KR21-buffer-kind.md): the kind of a buffer (a file, the predefines buffer, `<stdin>`, the scratch space, a module's copy of a file), set when Kiln makes it. Low priority. | S | No | 41 |
| 23 | **PR #61 fix round 3, two clang/Kiln differences** (low; Slip is conservative on both, no wrong equal). (a) **Range-for `!=`:** clang 19 selects `::operator!=` on both sides of the pair; Kiln's `by_stmt` follows the definition context, so Slip says `Changed`. (b) **`co_await` with a non-dependent promise** (shapes `ndp_await`, `glam_ndp`, `ndp_nondep_operand`): clang looks the operator up again in `getCurScope()` in its `TransformCoawaitExpr` (a clang FIXME); Kiln follows the definition context, and Slip refuses. **Question:** which does Kiln intend to match? | Question | No | none |
| 24 | **G-1: `Ast::symbol_mentions(d) -> &[DeclId]`**, the class, enumeration and template entities that appear in `d`'s mangled name. Class: a moving unit named in the mangled name of a symbol defined outside the plan. S2's kind 2 never ties a moving unit to the symbols that mention it, inside `--from` and outside it. Slip also needs WP-3867's `Elsewhere` answer and `USED`, and a symbol key for entities outside `--from` (Kiln's mangled-name digest would do). Reproduction below. | S to M | Yes: fails open (a link error naming the symbol); about 0 on LLVM `lib/Support`, more on plans that leave out the libraries that define declared functions. | 44 |
| 25 | [KM1](KM1-members-after-a-specialisation.md) (WP-221): after an explicit specialisation's definition completes a declaration made in an earlier opening, Kiln lists the specialisation and every later declaration of the opening in the earlier opening (`members`, `lexical_ctx`), and none in this one. The member-function trigger is the worst case, not the only one (WP-221 review, finding 4): in the control with no member function (`template <> struct C<char> { int x; };`), `C<char>`'s definition is still missing from `members(N2)`. The specialisation's definition reuses the `DeclId` whose lexical context is `N1`, whereas a plain class's redeclaration is listed in `N2`. Only `g` and the declarations after it are listed correctly there. | Defect | Yes on libc++ (every TU including `<string>` refuses); not on LLVM. | 46 |
| 26 | **WP-221 review, finding 2: the file range a declaration's text occupies.** `editable_file_range` returns, for an end written by a macro, either the argument spelling or the whole invocation, and Slip cannot tell which. Wanted: the file range a declaration's text occupies, every macro invocation it touches included whole; or the current range plus a tag saying which kind it is. `#define PAIR(a, b) a b` then `PAIR(struct A { int v; };, struct B { int w; };)`: `A` and `B` get their argument spellings, so their union holds neither `PAIR(` nor `)`. | S | No (harmless while each argument expands once; test `render_wp221_argument_spelled_spans`) | none |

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
- **Where the finding came from.** It was inferred from Slip's `relocate/keyless.rs`, which reads `classes()` and `enums()` and never `namespaces()` (ledger row 9). That is a Slip defect. kiln-helper also answered on 2026-11-29 (batch 11, item 4) that this already works.

## Pending elsewhere

- `udir_refs_by_hi` and `is_local_decl`: pending with WP-195 FR2, which adds them on its branch.
- Already done at Kiln: `namespace alignas(8)` is diagnosed (WP-3831). The friend-head rejects-valid regression is fixed (WP-3782).
