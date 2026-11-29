#include "dep/dep.h"
namespace acme {
struct Derived : legacy::Base {
  constexpr int f() const override { return 2; }
  constexpr int via() const { return legacy::Base::f(); }
};
constexpr int count() {
  int size = 3;
  return size;
}
}
struct Leaf : acme::Derived {
  constexpr int f() const override { return 4; }
};
static_assert(Leaf{}.via() == 4);
static_assert(acme::count() == 3);
