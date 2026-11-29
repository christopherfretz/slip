// std: c++20
#include "side.h"

namespace N {
template<class T> int peek(const T&);
template<class V> struct S {
  template<class U> struct In {
#ifdef B
    template<class T> friend int N::peek(const T&);
#else
    template<class T> friend int peek(const T&);
#endif
  };
};
}
