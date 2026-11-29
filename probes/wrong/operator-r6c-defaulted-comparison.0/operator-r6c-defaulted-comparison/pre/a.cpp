#include "dep/dep.h"
namespace acme {
constexpr bool operator==(legacy::Dep a, legacy::Dep b) { return a.v == b.v; }
struct Wrap {
  legacy::Dep d;
  constexpr bool operator==(const Wrap &) const = default;
};
}
static_assert(acme::Wrap{{3}} == acme::Wrap{{3}});
struct GW {
  legacy::Dep d;
  constexpr bool operator==(const GW &) const = default;
};
static_assert(GW{{2}} == GW{{2}});
