#include "side.h"
// WP-156 fix round 5 (WA-B): a dependent type or template in a placeholder's
// type-constraint has no specialisation's row (Kiln §18.9); renaming `n::S::X`
// makes it find `Base::X`. The specialisation fails closed until a later
// package reads `DeclArena::written_decl_type` (KT1 2.1).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { auto g = [] { C<typename T::X> auto v = 0; return v; }; return g(); }
int u = fb<n::S>();
