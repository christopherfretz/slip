// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<auto K> int peek(int(&)[K]);
template<class V> struct S {
#ifdef B
  template<int K> friend int N::peek(int(&)[K]);
#else
  template<int K> friend int peek(int(&)[K]);
#endif
};
}
