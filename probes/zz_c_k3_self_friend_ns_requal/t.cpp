// std: c++20
#include "side.h"
namespace N {
template<class T> struct X {
#ifdef B
  template<class U> friend struct N::X;
#else
  template<class U> friend struct X;
#endif
};
X<int> x;
}
