#include "dep/dep.h"
namespace acme {
struct Mine {
  friend constexpr int to_string(const Mine &) { return 1; }
};
}
static_assert(acme::to_string(acme::Mine{}) == 1);
