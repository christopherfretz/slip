#include "side.h"
// WP-207 (SF3 / K4): `VS<n::S>::g(Base::X *)` is virtual with the exact same
// key on both sides, inheriting from `I<T>` indirectly through `Mid<T>` (which
// does not override `g`). On side A `VS<n::S>::g` overrides nothing; on side B
// it overrides indirect base `I<n::S>::g(Base::X *)`. Filtering override keys
// to direct bases only makes `VS<n::S>::<definition>` equal.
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
template <class T> struct Mid : I<T> {};
template <class T> struct VS : Mid<T> {
  virtual int g(Base::X *) const { return 2; }
};
VS<n::S> vs{};
