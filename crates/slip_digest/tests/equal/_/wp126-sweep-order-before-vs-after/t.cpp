// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 6 - both orders, A: after / B: before):
// primary class template defined AFTER befriending class (unqualified friend
// introduces X) vs defined BEFORE befriending class (qualified friend N::X).
template<class T> struct Box {};
namespace N {
#ifdef B
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X { int m; };
#endif
struct S {
#ifdef B
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class N::X;
#else
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class X;
#endif
};
#ifndef B
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X { int m; };
#endif
}
