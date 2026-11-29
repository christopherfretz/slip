#include "dep/planted.h"
namespace acme {
enum Mode { A = 1, B = 2 };
constexpr int sum() { return A + B; }
}
static_assert(acme::sum() == 3);
