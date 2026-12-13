// std: c++20
#include "side.h"
// WP-433 review probe: side A's unqualified friend class template finds the
// enclosing class template's member template `O<T>::X` ([namespace.memdef]/3
// searches class scopes up to the innermost namespace for an
// elaborated-type-specifier; clang CheckClassTemplate); side B names `N::X`.
namespace N {
template<class U> class X;
template<class T> struct O {
  template<class U> struct X;
  template<class V> struct S {
#ifdef B
    template<class U> friend class N::X;
#else
    template<class U> friend class X;
#endif
  };
};
}
