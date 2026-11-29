#include "dep/planted.h"
namespace acme {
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
  acme::Derived a{{1}};
  acme::Derived b{{2}};
  return swap(a, b);
}
static_assert(g() == 1);
