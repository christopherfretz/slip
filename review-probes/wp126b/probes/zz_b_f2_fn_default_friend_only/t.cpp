// std: c++20
#include "side.h"
namespace N { template<class T> int peek(T); }
struct S {
#ifdef B
  template<class T = int> friend int N::peek(T);
#else
  template<class T> friend int N::peek(T);
#endif
};
