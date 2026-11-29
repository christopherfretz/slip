// std: c++20
#include "side.h"
namespace N {
#ifdef B
template<class U = long> class X;
#else
template<class U = int> class X;
#endif
}
struct S { template<class U> friend class N::X; };
