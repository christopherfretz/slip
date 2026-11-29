// std: c++20
#include "side.h"
// WP-126 FR3 variant (found, not fixed): as `-fn-tmpl-in-class-tmpl-requalify`, with a
// requires-clause.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> requires C<T> void f(T);
template<class V> struct S {
#ifdef B
  template<class T> requires C<T> friend void N::f(T);
#else
  template<class T> requires C<T> friend void f(T);
#endif
};
S<int> s;
}
