#include "dep/dep.h"
namespace legacy {
struct Mine {
  friend constexpr int to_string(const Mine &) { return 1; }
};
}
static_assert(to_string(legacy::Mine{}) == 1);
