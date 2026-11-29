#include "app.h"
namespace acme {
constexpr int entry() {
  Service s{legacy::ok(2)};
  return s.run(3);
}
}
static_assert(acme::entry() == 5);
static_assert(legacy::ok(7).code == 7);
