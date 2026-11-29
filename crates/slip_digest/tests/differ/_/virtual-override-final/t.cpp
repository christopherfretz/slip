#include "side.h"
// WP-207: `final` override in an instantiated class template.
// On side A `VS<n::S>::g(n::S::X *) final` is virtual and overrides nothing;
// on side B `VS<n::S>::g(Base::X *) final` overrides `I::g(Base::X *)`.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { virtual int g(Base::X *) const { return 1; } };
template <class T> struct VS : I {
  virtual int g(typename T::X *) const final { return 2; }
};
VS<n::S> vs{};
