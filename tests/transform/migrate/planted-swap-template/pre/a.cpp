#include "dep/planted.h"
namespace legacy {
struct Base {
  int v;
};
struct Derived : Base {};
constexpr int swap(Base &a, Base &b) {
  int t = a.v;
  a.v = b.v;
  b.v = t;
  return 1;
}
}
constexpr int g() {
  legacy::Derived a{{1}};
  legacy::Derived b{{2}};
  return swap(a, b);
}
static_assert(g() == 1);
