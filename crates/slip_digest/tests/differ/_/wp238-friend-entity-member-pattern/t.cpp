// std: c++20
#include "side.h"
// WP-238 (FD-1, kills entity mutant): EVERY_SPEC member friend (`FriendTarget::Type`,
// identical qualifier `Box<U>::`, empty `found`, `entity` = `Box::f` vs `Box::g`).
// Because `entity.is_some()`, `name` is not written: `entity` is the sole distinguishing field.
template <class T> struct Box {
  void f();
  void g();
};
struct S {
#ifdef B
  template <class U> friend void Box<U>::g();
#else
  template <class U> friend void Box<U>::f();
#endif
};
