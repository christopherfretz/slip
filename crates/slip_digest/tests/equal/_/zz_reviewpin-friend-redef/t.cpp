// std: c++20
#include "side.h"
// Review of PR #61 (Kiln WP-3709): an instantiated friend definition is a
// redeclaration of the namespace function; clang rejects the second
// definition ("redefinition of 'f'"), so Kiln must too (the probe expects
// side A to have errors; it is a check, not a fixture).
namespace n {
void f(int);
template <class T> struct A { friend void f(int) {} T x{}; };
}
n::A<int> a;
namespace n { void f(int) {} }
