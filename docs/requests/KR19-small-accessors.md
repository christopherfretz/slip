# KR19 — small accessors over facts Kiln already has or decides

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent, except item 9, which was **sent** with the lex record ([KL1](KL1-lex-record.md)) on 2026-11-30 at 13:1x ET, early, with the operator's go (Kiln WP: pending). Read at Kiln `fd3b10ed0` (Slip's pin) and Kiln main `76435783a`.

Each item is small and stands alone. Kiln may number them as separate WPs. Each says what is asked, its reproduction, the Slip code it deletes, its size and whether it blocks the migration. Items marked **design question** ask a question and leave the answer to Kiln. None of these items blocks the namespace move on LLVM. Item 9 matters most: Slip's stand-in for it fails open.

These are audit §6 rows 6, 7, 18, 23, 28, 29, 33 and 35, plus three items folded in: KG1, the per-opening `inline` record and the mem-initializer decision.

| # | Item | Size | Ledger row |
|---|---|---|---|
| 1 | Name token span and symbol on a declaration extent or written-reference row | S | 26 |
| 2 | Evaluation context on a written-reference row | S or M | 24 |
| 3 | Set `DeclMisc::local_extern` (Kiln WP-2080) | S | 11 |
| 4 | Template parameter to its template | S | 12 |
| 5 | The name an operator lookup set looked up | S | 23 |
| 6 | `#embed` and `__has_embed` rows | S | 18 |
| 7 | `macro_live_at(name, loc)` | S or M | 39 |
| 8 | All declarations named N in context C, after the parse | S or M | 35 |
| 9 | Per-opening written `inline` on a namespace definition | M (S if the parser holds the `Loc`) | 37 |
| 10 | String pieces of a string literal (KG1) | S | 19 |
| 11 | The mem-initializer decision per constructor (low priority) | S | none |
| 12 | Definition-ness for every declaration kind | S | 43 |
| 13 | Innermost enclosing namespace through classes, enums and functions | S | none |

## 1. The name token of a declaration or written reference

Slip re-lexes one token at a written name with default lexer options to find its span and spelling. Asked: on `DeclExtent` (`name` exists as a location) and on each `WrittenRef`, the name token's end (or length) and its identifier symbol, as the parser consumed it. Reproduction: `#define N name` then `int N;` (the name's location is in a macro expansion; its spelling is `name`), and an identifier with a UCN, `int été;`. Deletes `slip_kiln/src/written.rs` `identifier_span` 985 and `token_at` 1008-1035, and `slip_script/src/kiln_subject/references.rs` `identifier_at` 338-354.

## 2. Evaluation context on a written-reference row

Kiln WP-3718 (KG3, at `fba458ceb`) records rows in a lambda's requires-clause and for enclosing-dependent names in a generic lambda's body, which removes the first reason for Slip's S6 exclusion. Slip may still need to know whether a row is inside an unevaluated operand (`sizeof`, `decltype`, `noexcept`, `typeid` of a non-polymorphic operand, a requires-expression). Asked: one flag per row, set from the evaluation-context stack Kiln keeps while parsing. Reproduction: `template <class T> auto f(T t) -> decltype(g(t));` and `[]<class T>(T t) requires requires { sizeof(h(t)); } {}`. Deletes `slip_digest/src/walk.rs` `is_s6_excluded` 1120 and its 10 counter sites. **Design question:** is Kiln's evaluation context at the point of recording the same as [expr.context]'s at that point (for example inside a lambda body that is itself inside `decltype`)?

## 3. `DeclMisc::local_extern` is never set (Kiln WP-2080)

Kiln declares the bit and no code writes it. Reproduction: `void f() { extern int x; void g(); }`. Neither `x` nor `g` has `local_extern()`. Deletes the derivation in `slip_refactor/src/relocate/mod.rs` `is_block_scope_namespace_member` 837-846. This is a defect fix, not an accessor.

## 4. From a template parameter to its template

A template parameter's semantic context is the template's context, so Slip builds a map from every parameter list. Asked: `Ast::template_of_param(p) -> Option<DeclId>`, the template, partial specialization or template template parameter whose head declares `p`. Kiln has `set_param_owner` for function parameters only. Reproduction: `template <class T, class U = decltype([] {})> struct S;`. The closure's owner is `U`, and Slip needs `S`. Deletes `slip_refactor/src/relocate/mod.rs` `template_params` 817-832 and the walk in `closure_text_owner` 788-814.

## 5. The name an operator lookup set looked up

`OperLookups` sets hold candidates (declaration, found), not the name that was looked up. Slip derives it from the opcode, and must not widen `!=` to the `operator==` that C++20 rewriting also looks up. Asked: the looked-up `DeclName` per set, or per set the list of names when a rewrite looked up more than one. Reproduction: `template <class T> bool ne(T a, T b) { return a != b; }`. Deletes `slip_digest/src/gpat.rs` `oper_decl_name` 428 (`binary_oper` 441, `unary_oper` 481). **Question:** is one set kept per name looked up, or one merged set?

## 6. `#embed` and `__has_embed` rows

Slip scans every file it reads for the bytes `embed`, and refuses a `-D` whose replacement holds `embed`. Kiln has `SearchEvent::Embed` for an `#embed` or `__has_embed` that finds a resource (`spec/pp.md`, `#embed`). WP-3828 adds computed `#embed` rows with their operand macro reads (Kiln main). Asked: a row for every `#embed` directive and every `__has_embed` evaluation, including those that find nothing and those reached through a macro, kept in `PpRecord` with the directive's or the operator's location. Reproduction: `#define E __has_embed` then `#if E("missing.bin")` then `#endif`, plus `#embed "data.bin"` in an included file. Deletes `slip_kiln/src/session.rs` `embed_line` 789 and its caller in `read_files` 751, and the `-D` refusal near 165. **Question:** does `PpRecord` already hold all of these at Kiln main (coverage is unverified)?

## 7. Whether a macro is defined at a location

Slip decides whether a macro named like a namespace path component is defined at the destination opening, from `PpRecord::defs()` and `undefs()`. Asked: `PpRecord::macro_live_at(name, loc) -> Option<DefIx>`, the definition in force at a file location in the instance that holds it, in the order the preprocessor met directives. Reproduction: `#define v1 x` then `namespace a { }` then `#undef v1` then `namespace a::v1 { }`. Slip asks whether `v1` is a macro at the second opening. Deletes `relocate/destination.rs` `macro_component_at` 217-274 and `tu_pos` 193-206 (branch `wp/193-fr6` only). **Design question:** answer by query over the existing tables (with the sequence stamp of [KR15](KR15-skipped-inclusions.md) item 3), or record liveness?

## 8. All declarations named N in a context, after the parse

The script API's `lookup(name, scope)` builds a per-scope member index. Asked: a query over Kiln's lookup tables after the parse: all declarations named N that are members of context C, including hidden friends (flagged `ADL_ONLY`), the members of inline namespaces (flagged `VIA_INLINE`) and the enumerators an unscoped enumeration adds. `Ast::lookup_local(ctx, name)` comes close. **Question:** is `lookup_local` exact for this after the parse, or does it miss what qualified lookup would find through using-directives ([namespace.qual])? Kiln WP-3696 (unqualified lookup at a written position; design on Kiln branch `ext/design-3696`, `d127ee354`) is the larger version: it plans `N::f` in its first version and `a.f` later. Reproduction: `namespace ns { inline namespace v { void f(); } struct S { friend void f(S); }; }`; then `lookup("f", ns)`. Deletes `slip_script/src/kiln_subject/lookup.rs` `lookup_entities` 54, `lookup_in_scope` 97 and `build_index` 176.

## 9. The written `inline` of each namespace opening

`NamespaceData::INLINE` is propagated across reopenings, as Kiln's `spec/sema.md` intends ("the extension takes the first definition's inlineness"). It says whether the namespace is inline, not whether a given opening wrote `inline`. Slip moves openings, so it must know which openings carry the keyword. Asked: per namespace-definition opening, whether `inline` was written there, and the `Loc` of the keyword. That includes the `inline` of a nested namespace definition's component (`namespace a::inline b`). Cost: one bit and one `Loc` per opening.

Reproduction (re-check c of Slip WP-194, probes f1 and f1c). `a.h` and `b.h` are both included:

```cpp
// a.h
namespace legacy { inline namespace v1 { struct s {}; } }
// b.h
namespace legacy {
#define FI inline
namespace v1 { struct m {}; } }
```

Slip reads the tokens of `b.h`'s opening and takes the macro definition's `inline` for the opening's own. After the move, clang rejects the post-image: "no member named 'm' in namespace 'acme'; did you mean 'acme::v1::m'?". The counter-shape (probe f7) writes `inline` through a macro: `#define INL inline` then `namespace legacy::INL v1 { }`.

Deletes, on branches only: `relocate/opening.rs` `opening_writes_inline` 436-447 (`wp/194-fr2`, head `a3b396587`, through `slip_kiln::Tokens::lex_starts`), and `relocate/blocks.rs` `opening_written_inline` 1056-1058 and `root_declared_inline` 1028 (`wp/193-fr6`). Size: **M** (S if the parser already holds the keyword's `Loc`). It does not block the move on LLVM, which has no inline root namespace. Slip's stand-in fails open, so until this lands Slip must refuse an opening where a directive or a macro expansion lies between `namespace` and the name.

## 10. String pieces (KG1)

For a `StringLiteral` joined from several string-literal tokens, the location of each token, in order. Kiln keeps `loc()`, the first token's location. Asked in Slip's `docs/design/notes/m4-trusted-base-gaps.md` §8; this audit found no Kiln WP for it. (KG5, white space before the argument tokens of a `#`, is Kiln WP-3720 at `fba458ceb`.) Reproduction: `#define S(e) "x" #e` then `const char *p = S(a  b);`. Deletes condition 3's reconstruction in `slip_digest/src/relax_str.rs` (`align_stringize_literal` 234).

## 11. The mem-initializer decision per constructor (low priority)

Slip cannot tell, for a constructor of a class template pattern, whether Kiln's `check_mem_inits_of` resolved its mem-initializers, kept them as a pattern, or skipped them. So Slip infers that the initializers are "outside the AST" and refuses. Asked: either a per-constructor `ctor_inits: Resolved | Pattern | Skipped`, or a `PatternMemInits` record for every skipped constructor, INVALID ones included, with an `invalid` flag. Reproduction: `template <class T> struct S : T { S() : T(1), m(2) {} int m; };`. Deletes `slip_digest/src/decl_class.rs` `mem_inits_outside_ast` 335-343 (line 356 on `wp/214-fr2`). A review of WP-214 (Q3) found that this code only refuses and is not a workaround. That is why it is low priority and has no ledger row.

## Not in this request

`udir_refs_by_hi` and `is_local_decl` are pending with WP-195 fix round 2, which is adding them on its branch now.

## What Slip does until then

Each stand-in fails closed except item 9 (ledger row 37), which fails open, and item 7 (ledger row 39, branch only). Ledger rows 12, 18, 19, 23, 24, 26, 35, 37, 39 and 43 (row 11 deleted by WP-219: Slip calls `Ast::is_block_scope_extern`).

## 12. Definition-ness for every declaration kind

`Ast::definition(d)` is set where a function's body is and at a class's or enumeration's `{`. It is not set for a variable, a deleted function or a function defaulted on its first declaration, although each of these declarations is a definition ([basic.def]/2, [dcl.fct.def.delete], [dcl.fct.def.default]). Kiln decides a variable's definition-ness in `Sema::is_var_definition`, which is `pub(crate)`, so Slip keeps a copy of it that lacks [depr.static.constexpr].

Asked: either `Ast::definition` set for these declarations too, or a public `Ast::is_definition(d)` that answers for every declaration kind with Kiln's own rules. Reproduction: `namespace n { inline int v = 1; extern int w; void d() = delete; struct S { S() = default; static constexpr int c = 1; }; } constexpr int n::S::c;`. Clang's answers are definitions for `v`, `d`, `S::S()` and the in-class `c`, and no definition for `w` and the out-of-class `c` (C++17). Deletes `slip_refactor/src/relocate/defined.rs` `is_var_definition` 613-628 and the deleted and defaulted arm of `is_func_defined_here` 541-549 (ledger row 43). The pure-virtual arm is Slip's own S2 policy (a function that needs no definition) and stays. Also a candidate to delete: the copy in `slip_digest/src/units.rs`.

## 13. Innermost enclosing namespace through classes, enums and functions

`Ast::redecl_context` and `Ast::semantic_parent` skip transparent `LinkageSpec` and `Export` contexts in one step, which collapses direct enclosing-namespace queries (`ns_refs::enclosing_namespace`, `query::designator` non-block path and `designator_scope_chain`). Finding the innermost enclosing namespace through arbitrary enclosing classes, enumerations and functions still requires a per-step loop across nine Slip sites: `slip_refactor/src/relocate/keyless.rs` (`enclosing_namespace`), `slip_digest/src/gpat.rs` (`semantic_enclosing_namespace`), `slip_kiln/src/written_assoc.rs` (`innermost_namespace`), `slip_refactor/src/relocate/mod.rs` (`NsCache::nearest_ns`), `slip_refactor/src/relocate/survey_adl.rs` (`add_enclosing_ns_with_inlines`), and the block-scope-extern climbs in `slip_digest/src/keys.rs` (`parent_scope`), `slip_digest/src/decl_scope.rs` (`semantic_scope`), `slip_digest/src/query.rs` (`designator`, `block_first`) and `slip_refactor/src/rename/subjects.rs` (`declared_scopes`).

Asked: `Ast::enclosing_namespace(&self, d: DeclId) -> DeclId`, returning the primary `DeclId` of the innermost `Namespace` or `TranslationUnit` semantically enclosing `d` (climbing through classes, enumerations, functions, `LinkageSpec` and `Export`). Reproduction: `namespace a { struct S { void m() { struct Local {}; } }; }` — `enclosing_namespace(Local)` returns primary `a`, and for a global declaration returns `ast.tu`. Deletes the nine climb loops above (WP-230; sent 12-01 ~15:00 directly).
