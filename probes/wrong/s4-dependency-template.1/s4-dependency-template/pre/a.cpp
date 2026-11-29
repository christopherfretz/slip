#include "dep/dep.h"
namespace acme {
namespace sub {
struct Mine {
  int v;
};
}
constexpr int hash_value(const legacy::DepBox<sub::Mine> &b) { return b.val.v; }
}
constexpr int call() {
  legacy::DepBox<acme::sub::Mine> b{{17}};
  return legacy::hash_value(b);
}
static_assert(call() == 17);
