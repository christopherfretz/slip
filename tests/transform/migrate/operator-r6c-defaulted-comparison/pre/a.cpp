#include "dep/dep.h"
namespace legacy {
constexpr bool operator==(Dep a, Dep b) { return a.v == b.v; }
struct Wrap {
  Dep d;
  constexpr bool operator==(const Wrap &) const = default;
};
}
static_assert(legacy::Wrap{{3}} == legacy::Wrap{{3}});
