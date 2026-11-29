// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
namespace N { template<C T> int peek(T); }
struct S {
#ifdef B
  template<class T> requires C<T> friend int N::peek(T);
#else
  template<C T> friend int N::peek(T);
#endif
};
