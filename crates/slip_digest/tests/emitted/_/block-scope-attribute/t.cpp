#include "side.h"
// WP-609: a block-scope declaration with `constructor`, `destructor` or `used`
// marks the function around it, also where no definition is found for it. A
// function defined further down inherits the attribute, and is marked itself
// too (`runs`), also where a friend declaration comes between the two, or is the
// definition (`late`, `inside`; Kiln WP-5751). `elsewhere` and `kept` are defined nowhere here: a mark
// too many. A label marks only with a definition (`labelled`).
template <class U> int undefined() {
  extern void elsewhere() __attribute__((constructor));
  return sizeof(U);
}
template <class U> int undefined_used() {
  extern void kept() __attribute__((used));
  return sizeof(U);
}
template <class U> int undefined_labelled() {
  extern void labelled() __asm__("other");
  return sizeof(U);
}
template <class U> int defined() {
  extern void runs() __attribute__((constructor));
  return sizeof(U);
}
template <class U> auto befriended() {
  extern void late() __attribute__((constructor));
  return sizeof(U);
}
template <class U> auto befriended_inside() {
  extern void inside() __attribute__((destructor));
  return sizeof(U);
}
// `auto`: the body is instantiated at the call, before the friends.
#ifndef B
int use() {
  return undefined<int>() + undefined_used<int>() + undefined_labelled<int>() + defined<int>() +
         befriended<int>() + befriended_inside<int>();
}
void runs() {}
struct Set {
  friend void late();
  friend void inside() {}
};
void late() {}
#endif
