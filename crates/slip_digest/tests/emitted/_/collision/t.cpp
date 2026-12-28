#include "side.h"
// WP-609: a friend that a class template defines, with a declaration at block
// scope before it. The front end joins them (Kiln WP-5751; before, two entities
// had one key), so a declaration elsewhere names the definition, and it is
// marked. Nothing outside names the friend `alone`.
int before() {
  extern int hook(int) __attribute__((weak));
  return hook ? hook(0) : 7;
}
template <class T> struct Set {
  friend int hook(int) { return 50; }
  friend int alone(Set) { return 1; }
};
#ifndef B
int use() { return sizeof(Set<int>) + alone(Set<int>()); }
#endif
