#include "side.h"
// WP-609: a block-scope declaration with `constructor` or `used` says something
// only of a function that has a definition here. `runs` is defined further
// down and inherits the attribute, so it is marked itself too; `elsewhere` and
// `kept` are not defined.
template <class U> int undefined() {
  extern void elsewhere() __attribute__((constructor));
  extern void kept() __attribute__((used));
  return sizeof(U);
}
template <class U> int defined() {
  extern void runs() __attribute__((constructor));
  return sizeof(U);
}
#ifndef B
int use() { return undefined<int>() + defined<int>(); }
void runs() {}
#endif
