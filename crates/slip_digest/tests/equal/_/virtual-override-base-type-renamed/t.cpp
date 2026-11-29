#include "side.h"
// WP-207: a correct rename of `Base::X` -> `Base::Z` with the WA-2 shape
// (both the non-overriding `VS<n::S>` and an overriding `VS2<n::S>` whose
// signature and overridden function mention `Base::X`): mapped keys keep
// every unit equal.
struct Base {
#ifndef B
  struct X { int m; };
#else
  struct Z { int m; };
#endif
};
namespace n { struct S : Base { struct X { int m; }; }; }
struct I {
#ifndef B
  virtual constexpr int g(Base::X *) const { return 1; }
#else
  virtual constexpr int g(Base::Z *) const { return 1; }
#endif
};
template <class T> struct VS : I { constexpr int g(typename T::X *) const { return 2; } };
template <class T> struct VS2 : I {
#ifndef B
  constexpr int g(Base::X *) const { return 3; }
#else
  constexpr int g(Base::Z *) const { return 3; }
#endif
};
constexpr int call(const I &i) { return i.g(nullptr); }
constexpr VS<n::S> vs{};
constexpr VS2<n::S> vs2{};
int r1 = call(vs);
int r2 = call(vs2);
