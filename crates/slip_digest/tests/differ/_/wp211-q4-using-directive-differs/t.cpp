// std: c++20
#include "side.h"
// WP-211 FR1 (Q4 matrix udir): using namespace M in N; B is ill-formed in clang++-19
// (accepted by Kiln K-d), Slip fails closed so the pair differs.
namespace M {
template<class T> int peek(const T &);
}
namespace N {
using namespace M;
template<class V> class S {
#ifdef B
  template<class T> friend int N::peek(const T &);
#else
  template<class T> friend int peek(const T &);
#endif
};
}
