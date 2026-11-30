// std: c++20
#include "side.h"
// WP-211 (MF-C + include-mid-head operands pin): two friends in one macro and
// an #include in the middle of a friend head attribute every head name to its
// friend unit and meet it there. Neither side has any operand unit.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
#define TWO(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
template<class U> requires C<U> && D<U> class Z;
struct S {
#ifdef B
  TWO(N::)
  template<class U> requires C<U>
#include "mid.h"
  friend class N::Z;
#else
  TWO()
  template<class U> requires C<U>
#include "mid.h"
  friend class Z;
#endif
};
}
