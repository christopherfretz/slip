// std: c++20
#include "side.h"
// WP-126 item 1: friend function template specialisation naming a different template must differ.
namespace n {
template<class T> int f(T x) { return (int)x; }
template<class T> int g(T x) { return (int)x; }
template<class U> class Box {
  int p = 0;
#ifdef B
  friend int g<>(int);
#else
  friend int f<>(int);
#endif
};
}
