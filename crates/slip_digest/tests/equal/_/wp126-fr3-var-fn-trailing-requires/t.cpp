// std: c++20
#include "side.h"
// WP-126 FR3 variant: a trailing requires-clause on a friend function template, requalified.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> void f(T) requires C<T>;
struct S {
#ifdef B
  template<class T> friend void N::f(T) requires C<T>;
#else
  template<class T> friend void f(T) requires C<T>;
#endif
};
}
