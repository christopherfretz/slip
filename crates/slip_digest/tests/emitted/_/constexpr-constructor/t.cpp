#include "side.h"
// WP-155 fix round (B2, rule 4): a class with a constexpr constructor,
// initialised by it. clang emits nothing for Tr<int>::r (its
// initialisation is constant), and Kiln evaluates it (Kiln WP-5584): not
// marked.
struct P { constexpr P(int v) : v(v) {} int v; };
template <class T> struct Tr { static P r; };
template <class T> P Tr<T>::r{1};
#ifndef B
P *pp = &Tr<int>::r;
#endif
