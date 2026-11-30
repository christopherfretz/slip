# KR17 — the locations of the brackets and separators the parser consumed

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. It is in the family of [KE1](KE1-expression-extents.md) (expression extents). Read at Kiln `fd3b10ed0` (Slip's pin) and Kiln main `76435783a`. On both:
- `DeclExtent` has `full`, `own`, `name`, `qual`, `body`, `specs_end` and `end` (with `DeclEnd::semi()` and `prefix()`).
- An expression has `loc()` and `end_loc()`; for a call, `end_loc()` is the `)`.
- Kiln WP-3724 added the `(` of a `CXXUnresolvedConstructExpr`, and nothing else records an opening bracket or a separator.

## The Slip need

Slip edits parameter lists, argument lists and initializers: it adds a parameter, drops an argument, or wraps an initializer. Each edit needs the exact bytes of the `(`, the `)`, every `,` and the `:` of a constructor's initializer list, as the parser consumed them. Today Slip finds them by re-lexing and bracket matching:

```cpp
#define COMMA ,
#define ARGS(x) (x COMMA 2)
void f(int a = (1, 2), int (*g)(int) = nullptr) noexcept;   // which ',' separates parameters?
struct S { S() : m((1, 2)), n{3} {} int m, n; };              // where does the init list end?
int r = h ARGS(1);                                             // the call's '(' and ',' come from macros
auto v = std::max<int>(a, (b, c));                             // is ')' the call's, or a parenthesized operand's?
```

## What is asked

Recorded on request (as with written references), in cold side tables:

1. **Per function declarator, the `(` and `)` of its parameter list**, and the `,` between parameters (or each parameter's end, which gives the same). This includes an empty list and a variadic `...`.
2. **Per call, `new`-expression with arguments, functional cast and constructor call with parentheses or braces, the opening bracket** (the closing one is `end_loc()`), and the `,` between arguments.
3. **Per constructor definition, the `:` of its mem-initializer list**, and the `(` or `{` and its closing bracket of each mem-initializer.
4. **Per statement that ends in `;`, the `;`**, as `DeclEnd::semi()` already does for declarations.

Each is a `Loc` (a macro location where the token came from an expansion, as Kiln's other locations are). Cost target: 4 bytes per recorded bracket, nothing when recording is off.

## Slip code it deletes

| Ledger row | Slip location | What it does today |
|---|---|---|
| 25 | `slip_script/src/kiln_subject/calls.rs:860` (`kind_of(close)`), `:1062` (`expanded_kinds_around`); `slip_kiln/src/parse.rs:190-262` | classifies a call's `)` and an argument's neighbours by re-lexing |
| 40 | `wp/185-fr5` only (`379ba8d85`): `slip_digest/src/tree/extents.rs` `param_list_extent` 357, `scan_param_parens` 464, `ctor_init_extent` 549, `scan_balanced_delim` 582, `arg_list_extent` 643, `decl_extent_fallback` 732, `stmt_extent` 786, `next_semicolon_end` 979, `scan_to_semicolon_after` 985, `find_next_punct` 1010 | bracket matching over the bytes |

These are audit §6 rows 22 and 26.

## Size and the migration

**M**: recorded where the parser consumes each token, with no new analysis. Item 4 for declarations is already **S** (`DeclEnd::semi()`). It does not block the migration: the namespace move edits qualifiers, not lists. It blocks API-D1b (the edit tree's list-level edits) and the script API's `arguments_as_written`.

## Design or implementation

| Part | Kind |
|---|---|
| 1-4 The `Loc`s | **Implementation.** |
| Question: one generic "bracket pair and separators" side table keyed by the owning node, or a column per node kind? | **Design question**, Kiln's choice. |
| Question: for a bracket that a macro expansion made (`h ARGS(1)`), should the record hold the expansion location only, or also the spelling? Slip refuses edits inside expansions either way and needs to know that it is in one. | **Design question.** |

## What Slip does until then

The script API refuses an argument whose neighbours it cannot classify ("not all of the argument"). The 185 scanners have no caller on `main`. Ledger rows 25 and 40.
