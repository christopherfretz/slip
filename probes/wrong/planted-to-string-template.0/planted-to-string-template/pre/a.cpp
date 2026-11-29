#include "dep/planted.h"
namespace acme {
struct Item {
  int v;
};
constexpr int to_string(const Item &x) { return x.v; }
}
constexpr int g() {
  acme::Item x{1};
  return to_string(x);
}
static_assert(g() == 1);
