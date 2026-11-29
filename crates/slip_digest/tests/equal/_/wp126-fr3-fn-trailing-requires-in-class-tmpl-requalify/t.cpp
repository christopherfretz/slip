// std: c++20
#include "side.h"
// WP-126 FR3 variant (found, not fixed): as `-fn-tmpl-in-class-tmpl-requalify`, with a
// trailing requires-clause.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> void f(T) requires C<T>;
template<class V> struct S {
#ifdef B
  template<class T> friend void N::f(T) requires C<T>;
#else
  template<class T> friend void f(T) requires C<T>;
#endif
};
S<int> s;
}
