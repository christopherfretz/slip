// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change, scratch/k1.cpp): N::peek takes `const T &`, friend takes `T *`;
// unqualified declares a new hidden friend while qualified fails to match at instantiation.
namespace N {
template<class T> int peek(const T &);
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(T *);
#else
  template<class T> friend int peek(T *);
#endif
};
}
