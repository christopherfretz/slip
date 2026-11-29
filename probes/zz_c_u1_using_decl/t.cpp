// std: c++20
#include "side.h"
namespace M { template<class U> struct X; }
namespace N {
using M::X;
struct S {
#ifdef B
  template<class U> friend struct M::X;
#else
  template<class U> friend struct X;
#endif
};
}
