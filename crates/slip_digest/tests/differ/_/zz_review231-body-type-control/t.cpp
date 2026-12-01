#include "side.h"
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T> int g(T) { return sizeof(typename T::X); }
int u = g(n::S{});
