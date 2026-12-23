#include "side.h"
// WP-609: the front end does not join a friend that a class template defines
// with a declaration at block scope before it, so two entities have one key.
// Whether a declaration elsewhere names the definition is then not known, and
// the units of a collision are marked. The friend `alone` collides with
// nothing, and nothing outside names it.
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
