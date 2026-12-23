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

Expected: the row of `==` stays as it is, `!=` at 1:88 is named as not reached,
nothing is charged for it, and the key says `unaccounted=0 cert=1`.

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

## What `cert=1` then means

Every entry has a row, or lies after a recorded stop. "After the stop" covers
the later requirements and the rest of the failing one, such as the `&` of
`&T::nope`. An entry without a row for any other reason stays charged.

The failing row, with its routes, is the evidence for the stop, so a comparison
of two images has to keep it.
