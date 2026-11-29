#include "side.h"
// WP-207: run-time form of the WA-2 probe (virtual override flips through a
// one-sided derived member when `n::S::X` is renamed to `h` and `typename T::X`
// falls through to `Base::X`).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { virtual int g(Base::X *) const { return 1; } };
template <class T> struct VS : I { int g(typename T::X *) const { return 2; } };
int call(const I &i) { return i.g(nullptr); }
VS<n::S> vs{};
int r = call(vs);
