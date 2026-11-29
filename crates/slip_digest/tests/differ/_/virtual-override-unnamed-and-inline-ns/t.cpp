#include "side.h"
// WP-207 adversarial variant (unnamed and inline namespaces): both an inline
// namespace specialisation and an unnamed-namespace specialisation detect the
// virtual override flip in their `<definition>`.
inline namespace v1 {
struct Base { struct X { int m; }; };
struct I { virtual int g(Base::X *) const { return 1; } };
}
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
namespace {
template <class T> struct VSAnon : I { int g(typename T::X *) const { return 2; } };
VSAnon<n::S> vs_anon{};
}
inline namespace v1 {
template <class T> struct VSInline : I { int g(typename T::X *) const { return 3; } };
VSInline<n::S> vs_inline{};
}
