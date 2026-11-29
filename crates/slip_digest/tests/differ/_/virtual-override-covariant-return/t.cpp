#include "side.h"
// WP-207: covariant return override in an instantiated class template.
// On side A `VS<n::S>::g(n::S::X *)` returns `RDer *` and overrides nothing;
// on side B `VS<n::S>::g(Base::X *)` overrides `I::g(Base::X *)` with a
// covariant return type.
struct RBase { int a; };
struct RDer : RBase { int b; };
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { virtual RBase *g(Base::X *) const { return nullptr; } };
template <class T> struct VS : I { RDer *g(typename T::X *) const { return nullptr; } };
VS<n::S> vs{};
