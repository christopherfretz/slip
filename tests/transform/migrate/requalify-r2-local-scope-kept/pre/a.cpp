#include "dep/dep.h"
namespace legacy {
struct Derived : Base {
  constexpr int f() const override { return 2; }
  constexpr int via() const { return f(); }
};
constexpr int count() {
  int size = 3;
  return size;
}
}
struct Leaf : legacy::Derived {
  constexpr int f() const override { return 4; }
};
static_assert(Leaf{}.via() == 4);
static_assert(legacy::count() == 3);
