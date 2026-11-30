// std: c++20
#include "side.h"
// Kiln K1 (WP-3737, 41741ec90): unqualified enclosing-member friend class
// template now records a `FriendFormKind::Class` row (`qualifier: None`, with
// `heads`), so `own_spelling::write_friend_heads_key` walks the friend's own
// head (including its `requires` lookup `f(U())`), requalifying `In` to `O::In`
// stays equal, and the reach audit has 0 unaccounted nodes.
char f(int);
struct O {
  template<class U> requires (sizeof(f(U())) == 1) struct In;
  struct S {
#ifdef B
    template<class U> requires (sizeof(f(U())) == 1) friend struct O::In;
#else
    template<class U> requires (sizeof(f(U())) == 1) friend struct In;
#endif
  };
};
