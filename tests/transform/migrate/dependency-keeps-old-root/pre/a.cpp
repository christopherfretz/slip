#include "app.h"
namespace legacy {
constexpr int entry() {
  Service s{ok(2)};
  return s.run(3);
}
}
static_assert(legacy::entry() == 5);
static_assert(legacy::ok(7).code == 7);
