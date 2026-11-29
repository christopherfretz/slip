#include "side.h"
// WP-207 (M1): `VS<n::S>::g(Base::X *)` is virtual with the exact same key on
// both sides; on side A it overrides nothing, while on side B it overrides
// `I<n::S>::g(Base::X *)`. Only the override keys in `VS<n::S>::<definition>`
// change; omitting override keys makes `VS<n::S>::<definition>` equal.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T> struct I {
  virtual int g(typename T::X *) const { return 1; }
};
template <class T> struct VS : I<T> {
  virtual int g(Base::X *) const { return 2; }
};
VS<n::S> vs{};
