// std: c++20
#include "side.h"
// Every operand is evaluated: one that `||` or `&&` skips counts (Kiln WP-5745).
// WP-3775 variant probe: parenthesised requires-clause spine and concept
// definition with logical && / || and nested requires-expression.
// Both sides are semantically identical (alias M vs N::S); verifies zero
// spurious operator lookups on parenthesised constraint spines.
namespace N {
struct S { int v; };
constexpr S operator+(S a, S b) { return {a.v + b.v}; }
}
namespace M = N;

template <class T>
concept HasPlus = requires(T a, T b) { a + b; };

template <class T>
concept NonEmpty = (sizeof(T) > 0);

template <class T>
concept Combined = (sizeof(T) == 999) || ((HasPlus<T>) && (NonEmpty<T>));

template <class T>
  requires ((Combined<T>) && (requires(T x) { x + x; }))
int add_it(T x) {
  return (x + x).v;
}

#ifdef B
int use(M::S s) { return add_it(s); }
#else
int use(N::S s) { return add_it(s); }
#endif
