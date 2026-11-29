// std: c++20
#include "side.h"
// WP-211 (MF-C, eq_q1_two_friends_one_macro_param): two friends in one parameterised macro.
template<class T> concept C = sizeof(T) > 0;
#define TWO(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
struct S {
#ifdef B
  TWO(N::)
#else
  TWO()
#endif
};
}
