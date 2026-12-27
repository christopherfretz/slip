// std: c++20
#include "side.h"
// WP-802: the right side of the satisfied `||` in `Combined` counts since Kiln WP-5745
// (`disjunct-after-satisfied`), so both sides are undecided. `equal/_/wp3775-parenthesised-requires-spine`
// is this spine with every operand evaluated. WP-3775 variant probe: parenthesised requires-clause spine and concept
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
concept Combined = ((HasPlus<T>) && (NonEmpty<T>)) || (sizeof(T) == 999);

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
