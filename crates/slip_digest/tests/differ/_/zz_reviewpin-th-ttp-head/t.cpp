// std: c++20
#include "side.h"
// Review of PR #61 (WP-3743 narrowing of TEMPLATE_HEAD): renaming n::S::X
// to h makes T::X find Base::X in a template-head; the instance must differ
// or fail closed, never be equal.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class U> struct Wrap { };
template <class T, template <decltype(sizeof(typename T::X))> class TT> int tt() { return 0; }
template <unsigned long> struct Z {};
int u = tt<n::S, Z>();
