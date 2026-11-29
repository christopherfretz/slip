#include "side.h"
// WP-207 adversarial variant (multiple / diamond inheritance and multi-level
// override chains):
// - `Chain<T>` overrides `I1::g` (which overrides `I0::g`) on side B only;
// - `Diamond<T>` inherits `Left` and `Right` (both virtually inheriting `VRoot`)
//   and overrides `Left::f` on side B only;
// - `Multi<T>` overrides both `M1::k` and `M2::k` simultaneously on side B only.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I0 { virtual int g(Base::X *) const { return 1; } };
struct I1 : I0 { int g(Base::X *) const override { return 2; } };
template <class T> struct Chain : I1 { int g(typename T::X *) const { return 3; } };

struct VRoot { virtual int f(Base::X *) const { return 1; } };
struct Left : virtual VRoot { int f(Base::X *) const override { return 2; } };
struct Right : virtual VRoot {};
template <class T> struct Diamond : Left, Right { int f(typename T::X *) const { return 3; } };

struct M1 { virtual int k(Base::X *) const { return 1; } };
struct M2 { virtual int k(Base::X *) const { return 2; } };
template <class T> struct Multi : M1, M2 { int k(typename T::X *) const { return 3; } };

Chain<n::S> ch{};
Diamond<n::S> dm{};
Multi<n::S> mu{};
