#include "side.h"
// WP-156 fix round 7 (the sixth review's WA-2; `spec/verify.md` §4 step 3,
// the named limit): on side A `VS<n::S>::g(n::S::X *)` overrides nothing and
// `call(vs)` is 1; on side B `typename T::X` finds `Base::X`, so
// `VS<n::S>::g(Base::X *)` overrides `I::g` and `call(vs)` is 2. The member
// is a derived unit on each side only (its key differs), and its class's
// `<definition>` lists no derived members, so no unit both sides have
// differs. WP-207 writes the virtual members and what they override into
// the instantiated class's `<definition>`.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { virtual constexpr int g(Base::X *) const { return 1; } };
template <class T> struct VS : I { constexpr int g(typename T::X *) const { return 2; } };
constexpr int call(const I &i) { return i.g(nullptr); }
constexpr VS<n::S> vs{};
int r = call(vs);
