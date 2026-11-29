#include "side.h"
// WP-207 adversarial variant (template / instantiation): partial
// specialisation (`PS<T *>`), nested class inside a class template
// (`Outer<T>::Inner`), and dependent base with a non-virtual member template
// alongside a virtual member (`DepBase<B, T>`).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
struct I { virtual int g(Base::X *) const { return 1; } };
template <class T> struct PS;
template <class T> struct PS<T *> : I {
  int g(typename T::X *) const { return 2; }
};
template <class T> struct Outer {
  struct Inner : I {
    int g(typename T::X *) const { return 3; }
  };
};
template <class BaseI, class T> struct DepBase : BaseI {
  template <class U> int mt(U) const { return 0; }
  int g(typename T::X *) const { return 4; }
};
PS<n::S *> ps{};
Outer<n::S>::Inner oi{};
DepBase<I, n::S> db{};
