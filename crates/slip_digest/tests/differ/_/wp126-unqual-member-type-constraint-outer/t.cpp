// std: c++20
#include "side.h"
// Kiln K1 (WP-3737, 41741ec90): unqualified enclosing-member friend class
// template inside an uninstantiated class template (valid C++20 on both sides,
// target `O::In` unchanged): `Same<U>` vs `Same<T>` differs solely through
// `own_spelling::write_friend_heads_key` reading the new `FriendFormKind::Class` row.
template<class X, class Y> concept Same = __is_same(X, Y);
template<class T> struct O {
  template<class U, Same<U> W> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Same<T> W> friend struct In;
#else
    template<class U, Same<U> W> friend struct In;
#endif
  };
};
