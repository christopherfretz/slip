// std: c++20
#include "side.h"

namespace N {
int g(int);
inline namespace I {
template<class V> class S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
}
