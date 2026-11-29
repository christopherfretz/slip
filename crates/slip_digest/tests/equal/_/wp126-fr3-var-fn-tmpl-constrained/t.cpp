// std: c++20
#include "side.h"
// WP-126 FR3 variant: a friend function template with a constrained parameter, requalified.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<C T> void f(T);
struct S {
#ifdef B
  template<C T> friend void N::f(T);
#else
  template<C T> friend void f(T);
#endif
};
}
