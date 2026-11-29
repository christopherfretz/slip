#include "side.h"
// WP-207: reverse direction of the WA-2 probe — `VS<n::S>::g(Base::X *)`
// overrides `I::g` on side A, and overrides nothing on side B once `n::S::h`
// is renamed to `X` and shadows `Base::X`.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct h { int m; };
#else
  struct X { int m; };
#endif
}; }
struct I { virtual int g(Base::X *) const { return 1; } };
template <class T> struct VS : I { int g(typename T::X *) const { return 2; } };
int call(const I &i) { return i.g(nullptr); }
VS<n::S> vs{};
int r = call(vs);
