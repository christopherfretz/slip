#include "side.h"
// WP-231 (Kiln WP-3920): a generic lambda's deduced return type with a
// dependent placeholder type-constraint (`[](auto x) -> C<typename T::X> auto`)
// emits 0 SpecRef rows at Kiln `fba458ceb`, so the enclosing specialisation's
// operand unit fails closed (`unsupported kiln/placeholder-constraint-spec-rows`).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fl() { auto g = [](auto x) -> C<typename T::X> auto { return x; }; return g(0); }
int u = fl<n::S>();
