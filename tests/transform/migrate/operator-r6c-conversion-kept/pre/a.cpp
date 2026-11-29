#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
  constexpr Mine(int x) : v(x) {}
  constexpr Mine(Dep d) : v(d.v + 2) {}
  constexpr operator Dep() const { return {v + 1}; }
};
}
constexpr int take_mine(legacy::Mine m) { return m.v; }
static_assert(legacy::take_dep(legacy::Mine{5}) == 6);
static_assert(take_mine(legacy::Dep{5}) == 7);
