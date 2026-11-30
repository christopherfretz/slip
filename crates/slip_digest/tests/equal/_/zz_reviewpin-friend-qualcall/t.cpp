// std: c++20
#include "side.h"
// Review of PR #61 (Kiln WP-3709): a qualified call to a namespace function
// whose definition is an instantiated friend of a class template.
namespace n {
void f(int);
template <class T> struct A { friend void f(int) {} T x{}; };
}
n::A<int> a;
#ifdef B
void h() { n::f(1); }
#else
void h() { using n::f; f(1); }
#endif
