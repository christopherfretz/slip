// std: c++20
#include "side.h"
// WP-211 (MF-C, eq_q1_two_friends_one_macro): two resolved friend class templates in one macro.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
#ifdef B
#define TWO template<class U> requires C<U> friend class N::X; template<int v> requires (v > 0) friend struct N::Y;
#else
#define TWO template<class U> requires C<U> friend class X; template<int v> requires (v > 0) friend struct Y;
#endif
struct S { TWO };
}
