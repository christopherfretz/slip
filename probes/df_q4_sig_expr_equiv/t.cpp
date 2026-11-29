// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<int K> int peek(int(&)[K+1]);
template<class V> struct S {
#ifdef B
  template<int K> friend int N::peek(int(&)[1+K]);
#else
  template<int K> friend int peek(int(&)[1+K]);
#endif
};
}
