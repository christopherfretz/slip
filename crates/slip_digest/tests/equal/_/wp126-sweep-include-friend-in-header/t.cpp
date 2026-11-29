// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 1 - #include reverse): primary class template
// declared in main .cpp, befriending class template in #included header.
template<class T> struct Box {};
namespace N {
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X;
}
#include "friend.h"
N::S<int> s;
