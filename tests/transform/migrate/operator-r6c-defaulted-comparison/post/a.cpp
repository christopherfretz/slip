#include "dep/dep.h"
namespace legacy {
constexpr bool operator==(Dep a, Dep b) { return a.v == b.v; }
} namespace acme {
struct Wrap {
  legacy::Dep d;
  constexpr bool operator==(const Wrap &) const = default;
};
}
static_assert(acme::Wrap{{3}} == acme::Wrap{{3}});
