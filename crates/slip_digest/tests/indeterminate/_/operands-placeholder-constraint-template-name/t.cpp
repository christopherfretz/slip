#include "side.h"
// WP-156 fix round 5 (WA-B): a dependent template in a placeholder's
// type-constraint has no specialisation's row (Kiln §18.9); renaming `n::S::Z`
// makes it find `Base::Z`. The specialisation fails closed until a later
// package reads `DeclArena::written_decl_type` (KT1 2.1).
struct Base { template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  template <class> struct Z { int m; };
#else
  template <class> struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { C<typename T::template Z<int>> auto v = 0; return v; }
int u = fb<n::S>();
