#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
  constexpr Mine(int x) : v(x) {}
  constexpr Mine(legacy::Dep d) : v(d.v + 2) {}
  constexpr operator legacy::Dep() const { return {v + 1}; }
};
}
constexpr int take_mine(acme::Mine m) { return m.v; }
static_assert(legacy::take_dep(acme::Mine{5}) == 6);
static_assert(take_mine(legacy::Dep{5}) == 7);
