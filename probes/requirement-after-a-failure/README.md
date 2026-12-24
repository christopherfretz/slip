# A requirement after the one that failed

A requires-expression stops at the first requirement that is not satisfied
([expr.prim.req.general]/5: lexical order, stopping at the condition that
decides the result). What is written after that point is not substituted. The
record charges each such entry to the check as a silent left-out choice, so the
check's key is not certified (`cert=0`), although nothing was looked up that the
record does not show.

A silent charge must not be waived in Slip: the record does not say why there
is no row, and Slip cannot tell "not reached" from "looked up and not
recorded" without reading the C++ a second time.

Front end: pin 93c1f65b6 (1.4.0).

## The one-line form

`two-requirements.cpp`, records at `-fclang-compat=19` and 22 beside it (the two
are equal), from

    kiln++ -std=c++20 -fclang-compat=<19 or 22> -w -fsyntax-only \
        -fkiln-written-ref-keys -fkiln-dump-written-refs two-requirements.cpp

    template <class A, class B> concept eq = requires (const A &a, const B &b) { a == b; b != a; };
    bool x = eq<unsigned long, const char *>;

Now:

    1:80-1:82  operator  '==' -> (unresolved) key=sat:eq<unsigned long, const char *> routes=none unsatisfied
    keys  key=sat:eq<...> rows=1 unaccounted=1 unsatisfied cert=0
    keys  key=sat:eq<...> unaccounted-silent=1:88 operator '!='

Expected: the row of `==` stays as it is and the key stays `cert=0`. The record
adds where the check stopped (the requirement with `==`), how many entries have
no row because their requirement comes later (1, the `!=` at 1:88), and that
reason. An entry without a row for another reason is counted apart from these.

## The library's keys

`library-keys.txt` holds the lines of six checks of libstdc++ 13.3.0 at C++23,
with the commands:

- `<string>`, level 19: the five blocked checks with a failed lookup,
  `__weakly_eq_cmp_with<unsigned long, const CharT *>` for the five character
  types. 33 of 113 standard headers have exactly these five at level 19.
- `<format>`, level 22: `__weakly_eq_cmp_with<int, char *>`. Eight of the
  header's twelve blocked checks with a failed lookup are of this form.

In each of the six, the first of four requirements fails and has its row. The
other three (`!=`, `==`, `!=`) are the whole charge, and the two aliases that
the check delegates to are certified.

## What may count as "after the stop"

**Later requirements: yes. The rest of the failing requirement: no.** Both
compilers go on inside a failing requirement in some forms, and what they
instantiate there changes a value while every row before it is equal.

`before.cpp` is a source and `after.cpp` is what a migration of namespace
`legacy` to `acme` makes of it. `dep.h` is not moved. The check is unsatisfied
in all images. `hit` finds `acme::hit(const K<int> &)` only after the move, and
looking at that candidate instantiates `K<int>`, which defines a friend.

| exit value, C++20 and C++23 | requirement | clang++ 19 | g++ 13, g++ 14 |
|---|---|---|---|
| `rest-gcc/` | `T::nope + hit(t);` | 7, 7 | 7, **50** |
| `rest-clang/` | `{ T::nope } -> Is<decltype(hit(t))>;` | 7, **50** | 7, 7 |

The records are the same in both images and at levels 19 and 22: a row for
`nope`, and silent charges for `hit` and `+`. The front end does not
instantiate `K<int>` in either program. In the second one it differs from
clang++ 19, which it follows at that level.

If the record counted `hit` as "after the stop" here, the two images would have
the same stop, the same count and equal rows, and a client that accepts such
checks would accept a wrong image.

### What was tried

`N` is `T::nope`, `H` is `hit(t)`. Two observers (the friend above, and a
static data member whose dynamic initializer runs earlier), C++20 and C++23,
clang++ 19, g++ 13, g++ 14; the same result with both observers and both
standards. Records at levels 19 and 22.

| what differs after the stop | value changes with |
|---|---|
| a later requirement: ten first failures (operator, call, type, static member, member, nested, nested concept, return type, `noexcept`, `&N`), each followed by `H` in a simple, compound, `noexcept`, type, nested and inner `requires` requirement | none |
| a later requirement in the first or second disjunct, or in both | none |
| the second operand of `&&` between constraints, inside a nested requirement, or in an atomic constraint of type `bool` | none |
| a parameter, or the body, after a parameter whose type fails | none |
| later template arguments: `Tys<typename N, decltype(H)>`, `Tys<decltype(N), decltype(H)>`, `In<N, sizeof(H)>`; `Any(N, H)` | none |
| the other operand: `N + H`, `(t == t) + H`, `nope(t) + H`, `N == H`, `N, H`, `N && H`, `N \|\| H`, `N = H`, `N[H]`, `t.nope[H]`, `N ? H : 0`, `true ? N : H`, `sizeof(N) + sizeof(H)` | g++ |
| a later argument: `fv(N, H)`, `fv(t == t, H)`, `fv(nope(t), H)`, `nope(N, H)`, `Any{N, H}` | g++ |
| the arguments of a callee that fails: `N(H)`, `t.nope(H)`, `(&t)->nope(H)`, `fv<typename N>(H)` | g++ |
| the operand of a cast or `new` whose type fails | g++ |
| `decltype(N, H)` as a template argument | g++ |
| an atomic constraint `(N + sizeof(hit(T{})) == 77)` without a requires-expression | g++ |
| the return-type constraint after an expression, or a `noexcept`, that fails | clang++ |

Clang 20 to 22 were not run.

An entry that needs the failed operand itself, such as the `&` of `&T::nope`
or the `+` above, has nothing to look up with. The record can say so as a reason
of its own. Its position after the stop is not one.

In the six checks of `library-keys.txt` every silent charge is a later requirement.

## What a client may accept

`cert=1` keeps its meaning: every entry has a row. A check that stopped is not
certified. A client may still take it as decided when all of these hold:

- both images stopped at the same requirement;
- every entry without a row, in both images, belongs to a later requirement;
- the failing row, with its routes, is there on both sides: it is the evidence
  for the stop.

The rest of the failing requirement is not in that set, and an entry without a
row for any other reason is not either.
