// std: c++20
#include "side.h"
template<int> struct Arr;
namespace N {
constexpr int K = 2;
using Sz = unsigned long;
template<class U, Arr<K> *p> struct X;
struct S {
#ifdef B
  template<class U, Arr<K> *p> friend struct N::X;
#else
  template<class U, Arr<K> *p> friend struct X;
#endif
};
}
