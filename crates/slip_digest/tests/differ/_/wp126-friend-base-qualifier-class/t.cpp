// std: c++20
#include "side.h"
// WP-126 item 1: friend class named through a base qualifier holding an instantiation-dependent operand.
int f(int);
#ifdef B
long f(long);
#endif
template<int N> struct Base { struct Y {}; };
template<class T> struct Outer : Base<8> {
  struct Inner { friend struct Base<sizeof(sizeof(f(T())))>::Y; };
};
