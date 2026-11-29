// std: c++20
#include "side.h"
namespace N {
#ifdef B
template<long> class X;
#else
template<int> class X;
#endif
}
struct S {
#ifdef B
  template<long V> friend class N::X;
#else
  template<int V> friend class N::X;
#endif
};
