// std: c++20
#include "side.h"
// WP-238 FR1 (MF1): non-dependent friend g<>(int) matched inside a class template
// (`FriendTarget::Type`, enters `write_unresolved_friend_form` with `entity = Some(g<int>)`)
// with a `requires false` arrival so `entity` is identical on both sides while `found`
// changes. Kills mutant MR2 (writing `found` only when `entity.is_none()`).
namespace acme {
#ifdef B
template <class U> requires false constexpr int g(U) { return 9; }
#endif
template <class U> constexpr int g(U) { return 1; }
template <class T> struct S {
  friend constexpr int g<>(int);
};
}
