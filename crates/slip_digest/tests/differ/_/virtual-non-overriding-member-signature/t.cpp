#include "side.h"
// WP-207 (M2): an instantiated virtual member that overrides nothing on either
// side still appears in `VS<n::S>::<definition>`'s virtual-overrides list, so a
// signature change that changes its key makes `VS<n::S>::<definition>` differ.
// Dropping members that override nothing would make both sides equal.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T> struct VS {
  virtual int g(typename T::X *) const { return 2; }
};
VS<n::S> vs{};
