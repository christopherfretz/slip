// std: c++20
#include "side.h"
// WP-211 (MF-C meaning change, df_q1_nttp_type_outer_in_two_friend_macro): V v vs int v inside two-friend macro.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X;
template<int v> struct Y;
#ifdef B
#define TWO template<class U> requires C<U> friend class N::X; template<int v> friend struct N::Y;
#else
#define TWO template<class U> requires C<U> friend class N::X; template<V v> friend struct N::Y;
#endif
template<class V> struct S { TWO };
}
