#include "side.h"
// WP-609: a member function of a local class with an assembler label has no
// unit of its own, and another declaration may have the same label: the
// definition of the function around it is marked, as for `constructor`. Also
// in a class two deep, inside a lambda, where nothing names it, and where it
// is not static. A declaration with a label that the body only refers to
// marks nothing.
template <class U> int member() {
  struct L { static int r() __asm__("a") { return 1; } };
  return L::r();
}
template <class U> int nested() {
  struct L { struct M { static int r() __asm__("b") { return 1; } }; };
  return L::M::r();
}
template <class U> int in_a_lambda() {
  auto l = [] {
    struct L { static int r() __asm__("c") { return 1; } };
    return L::r();
  };
  return l();
}
template <class U> int unnamed() {
  struct L { static int r() __asm__("d") { return 1; } };
  return sizeof(L);
}
template <class U> int object() {
  struct L { int r() __asm__("e") { return sizeof(U); } };
  return L().r();
}
template <class U> int plain() {
  struct L { static int r() { return 1; } };
  extern int other() __asm__("f");
  return L::r() + other();
}
#ifndef B
int use() {
  return member<int>() + nested<int>() + in_a_lambda<int>() + unnamed<int>() +
         object<int>() + plain<int>();
}
#endif
