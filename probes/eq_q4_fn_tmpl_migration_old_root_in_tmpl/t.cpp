// std: c++20
#include "side.h"

namespace old { template<class T> int peek(const T &); }
namespace nu {
template<class V> struct S {
#ifdef B
  template<class T> friend int ::old::peek(const T &);
#else
  template<class T> friend int old::peek(const T &);
#endif
};
}
