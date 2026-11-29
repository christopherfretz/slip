#include "dep/acme_y.h"
struct Y {
  static constexpr int X = 1;
};
namespace acme {
constexpr int g() { return ::Y::X; }
static_assert(g() == 1);
}
