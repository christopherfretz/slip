# Names after `^^` without a written-reference row

Read at Kiln 93c1f65b6392. No standard library is needed: the programs use `decltype(^^int)`.

## What is missing

The written-reference table has one row for each name written in the source: its place, what it names and, for a name
found by lookup, the route. After `^^` this holds only when the operand is read as a type: a class, an alias, a member
type, a template parameter, or a template-id of a class template. For the following operands there is no row for the
name:

function, variable, enumerator (also `E::e1`), class template, function template, variable template, alias template,
concept, namespace, namespace alias, data member, static data member, member function, and a member of a template
parameter (`^^T::a`).

The program is accepted, no diagnostic is given, and the same name in the same scope without `^^` has its row. In a
qualified operand (`^^q::f`, `^^S::a`) the part before the last `::` has its row; the last name has none.

## What we ask for

One row for the operand's name, with the entity it names and the same route the control has. `^^` finds the name by
ordinary lookup, so the route matters as it does for the control. In the control a class member has a row without a
route; the same is enough here. For `^^T::a` the control has a dependent row and one for each specialisation.
Which row kind it gets is yours to choose. For a function name the row should name what the reflection holds.

## Operands

| operand | written | row for its name | route | `^^q::x`: row for `q` / for the name | `^^::x`: row for the name | control without `^^`: row / route |
|---|---|---|---|---|---|---|
| type | `^^S` | yes, `type` | yes | yes / yes | yes | yes, `type` / yes |
| function | `^^f` | no | no | yes / no | no | yes, `expr` / yes |
| variable | `^^v` | no | no | yes / no | no | yes, `expr` / yes |
| enumerator | `^^e` | no | no | yes / no | no | yes, `expr` / yes |
| scoped enumerator | `^^E::e1` | no | no | yes / no | no | yes, `expr` / no |
| class template | `^^CT` | no | no | yes / no | no | yes, `template` / yes |
| function template | `^^ft` | no | no | yes / no | no | yes, `expr` / yes |
| variable template | `^^vt` | no | no | yes / no | no | yes, `expr` / yes |
| alias template | `^^AT` | no | no | yes / no | no | yes, `template` / yes |
| concept | `^^C` | no | no | yes / no | no | yes, `concept` / yes |
| alias | `^^A` | yes, `type` | yes | yes / yes | yes | yes, `type` / yes |
| class specialisation | `^^CT<int>` | yes, `template` | yes | yes / yes | yes | yes, `template` / yes |
| namespace | `^^n` | no | no | yes / no | no | yes, `nns` / yes |
| namespace alias | `^^na` | no | no | yes / no | no | yes, `nns` / yes |
| data member | `^^S::a` | no | no | yes / no | no | yes, `expr` / no |
| static data member | `^^S::s` | no | no | yes / no | no | yes, `expr` / no |
| member function | `^^S::g` | no | no | yes / no | no | yes, `expr` / no |
| member type | `^^S::M` | yes, `type` | no | yes / yes | yes | yes, `type` / no |

Two further programs: `dependent.cpp` (`^^T` has a row; `^^T::a` has none, its control has) and `template-argument.cpp`
(`G<^^f>` has none for `f`; `G<^^S>` and `H<f>` have). A base specifier cannot be written after `^^`; it is only reached
through a query, so there is no name and nothing is asked for.

## Splices

The splice position changes nothing. The row depends only on what is written after `^^` inside `[: :]`.

| splice position | written | row for the reflected name | route | control without `^^`: row / route |
|---|---|---|---|---|
| type | `typename [: ^^S :] s1;` | yes, `type` | yes | yes, `type` / yes |
| expression, function | `int h1() { return [: ^^f :](); }` | no | no | yes, `expr` / yes |
| expression, variable | `int h1() { return [: ^^v :]; }` | no | no | yes, `expr` / yes |
| namespace | `int h1() { return [: ^^n :]::x(); }` | no | no | yes, `nns` / yes |
| template | `typename [: ^^CT :]<int> s1;` | no | no | yes, `template` / yes |
| member | `int h1(S s) { return s.[: ^^S::a :]; }` | no | no | yes, `member` / no |
| base | `struct D : [: ^^S :] { };` | yes, `type` | yes | yes, `base` / yes |

`splice-of-variable.cpp` splices a named variable in each of these positions except the base clause. The name inside `[: :]` has its row and route
in all of them.

## Why a tool needs the row

**Moving a namespace.** `namespace a { int h() { return call<^^f>(); } }` with `f` in the global namespace. When `a` is
renamed to `b`, and a header already declares `b::f`, then `^^f` means `b::f`. The program still compiles and calls
another function. A tool that checks each written name's binding after the move sees this for `f()`. For `^^f` it has no
name to check.

**Renaming the entity itself.** A rename changes the declaration and every place that writes the name. The rows are the
list of those places. Two pairs in `rename/`, where the second file is the first one edited at the rows only:

- `before.cpp` to `after-by-rows.cpp`: `^^old` keeps the old name. The program no longer compiles.
- `before-hidden.cpp` to `after-hidden-by-rows.cpp`: `q::f` is renamed to `q::fresh`, and `^^f` now means the global `f`.
  The program compiles. The `static_assert` in each file shows that the reflection has changed.

The same holds for a variable, an enumerator, a template, a concept, a namespace and a member: a rename of any of them
has to edit its name after `^^`.

## Reproduce

    sh rows.sh <absolute path of kiln++>

writes `programs/<name>.rows` beside each program with

    kiln++ -std=c++26 -freflection -fsyntax-only -fkiln-dump-written-refs <name>.cpp

In each program a comment marks the lines: `operand` with `^^`, `control` without. g++ 16.1 (`-std=c++26 -freflection`)
accepts every program except `rename/after-by-rows.cpp`; Kiln gives the same answers.
