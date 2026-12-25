// std: c++26
#include "side.h"
// digest §4.3: a block-scope alias has no key, so the specialization that a
// reflection of it is an argument of has none (`key/local`), and the function
// that uses it is indeterminate.
template <auto V> struct Q;
int f() { using X = int; Q<^^X>* q = nullptr; return q == nullptr; }
