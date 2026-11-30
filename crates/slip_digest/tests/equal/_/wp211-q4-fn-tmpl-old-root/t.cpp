// std: c++20
#include "side.h"
// WP-211 (Q4 variant): old-root migration (old::peek -> ::old::peek) in class template.
namespace old { template<class T> int peek(const T &); }
namespace nu {
template<class V> struct S {
#ifdef B
  template<class T> friend int ::old::peek(const T &);
#else
  template<class T> friend int old::peek(const T &);
#endif
};
S<int> s;
}
