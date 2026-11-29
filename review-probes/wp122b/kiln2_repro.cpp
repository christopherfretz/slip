// Kiln #2 reproduction (shape of libstdc++ 14 bits/stl_iterator_base_types.h:196:14,
// whose forward declaration is bits/iterator_concepts.h:74-75).
// A partial specialisation is declared, then redeclared with its definition.
// clang-19 matches P<long*> against the MOST RECENT declaration's head
// (the definition's requires-clause, which sees f(long) under -DB);
// Kiln matches it against the FORWARD declaration's head (spec.rs:632-656:
// the definition's head goes only to Sema::templ.partial_def_head).
// clang++-19 -std=c++20 -fsyntax-only kiln2_repro.cpp        -> ok (v == 1)
// clang++-19 -std=c++20 -fsyntax-only -DB kiln2_repro.cpp    -> ok (v == 0)
// Kiln with -DB: the v == 0 assertion fails (Kiln computes v == 1).
char f(int);
template <class T> struct P { static constexpr int v = 0; };
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
#ifdef B
long f(long);
#endif
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { static constexpr int v = 1; };
#ifdef B
static_assert(P<long*>::v == 0);
#else
static_assert(P<long*>::v == 1);
#endif
