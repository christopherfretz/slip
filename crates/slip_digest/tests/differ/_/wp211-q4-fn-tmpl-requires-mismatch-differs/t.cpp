// std: c++20
#include "side.h"
// WP-211 (fail-closed pin, Q4 requires mismatch): N::f has `requires C<T>`, friend
// has `requires D<T>`; clang++-19 gives both sides one meaning inside the class
// template (declaring an undeclared friend N::f), while Slip fails closed so the pair differs.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class T> requires C<T> void f(T);
template<class V> struct S {
#ifdef B
  template<class T> requires D<T> friend void N::f(T);
#else
  template<class T> requires D<T> friend void f(T);
#endif
};
}
